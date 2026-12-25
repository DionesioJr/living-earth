use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use bytemuck::{Pod, Zeroable};
use earth_core::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M, SEMI_MINOR_AXIS_M};
use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;
use earth_core::time::{CivilTime, Instant};
use earth_core::weather::{Weather, WeatherField, WeatherGrid};
use glam::{DVec3, Vec3};
use wgpu::util::DeviceExt;

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout};
use crate::renderer::Gpu;

const LONGEST_FORECAST_DISTANCE_S: f64 = 3.0 * 3600.0;
const CLOUD_HEIGHT_M: f64 = 1_500.0;
const HIGHEST_GROUND_M: f64 = 6_000.0;
const GROUND_COLUMNS: usize = 360;
const GROUND_ROWS: usize = 181;
const CLEAR_STEPS: i32 = 6;
const CLEAR_STEP_DEG: f64 = 0.25;
const CLEAR_BELOW_PERCENT: f64 = 0.5;
const PATTERN_SIZE: usize = 512;
const PATTERN_REPEAT_M: f64 = 240_000.0;
const RINGS: u32 = 32;
const SEGMENTS: u32 = 96;
const DETAILED_REACH: f64 = 0.75;
const DETAILED_SHRINK: u32 = 3;
const SIMPLE_SHRINK: u32 = 4;
const IMAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CloudView {
    up: Vec3,
    height: f32,
    east: Vec3,
    farthest_angle: f32,
    north: Vec3,
    ring_power: f32,
    eye: Vec3,
    detail: f32,
    pattern_origin: Vec3,
    shrink: f32,
    hidden_side: f32,
}

struct CloudField {
    cover: WeatherGrid,
    width: u32,
    height: u32,
    texels: Vec<[u8; 2]>,
    pattern: Vec<[u8; 2]>,
    valid_at: Instant,
    attribution: String,
}

pub struct CloudData {
    field: Option<CloudField>,
    incoming: Receiver<Result<Option<CloudField>, String>>,
    is_loading: bool,
    pub problem: Option<String>,
}

pub struct CloudFrame<'a> {
    field: &'a CloudField,
    is_detailed: bool,
    is_above: bool,
    eye: DVec3,
}

struct CloudBuffers {
    indices: wgpu::Buffer,
    cover: wgpu::TextureView,
    sampler: wgpu::Sampler,
    pattern: wgpu::BindGroup,
}

struct CloudImage {
    size: (u32, u32),
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

pub struct CloudLayer {
    image_pipeline: wgpu::RenderPipeline,
    covered_pipeline: wgpu::RenderPipeline,
    above_pipeline: wgpu::RenderPipeline,
    buffers: Option<CloudBuffers>,
    image: Option<CloudImage>,
    view: Option<(wgpu::Buffer, bool)>,
}

impl CloudData {
    pub fn start(data: &Path) -> Self {
        let (sender, incoming) = channel();
        let data = data.to_path_buf();
        thread::spawn(move || {
            let _ = sender.send(CloudField::open(&data));
        });
        Self {
            field: None,
            incoming,
            is_loading: true,
            problem: None,
        }
    }

    pub fn receive(&mut self) {
        if !self.is_loading {
            return;
        }
        match self.incoming.try_recv() {
            Ok(Ok(field)) => self.field = field,
            Ok(Err(problem)) => self.problem = Some(problem),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {}
        }
        self.is_loading = false;
    }

    pub fn is_loading(&self) -> bool {
        self.is_loading
    }

    pub fn frame(
        &self,
        now: Instant,
        eye: DVec3,
        exaggeration: f64,
        reach: f64,
    ) -> Option<CloudFrame<'_>> {
        let field = self.current(now)?;
        let place = Geodetic::from_ecef(eye);
        let lift = field.ground_lift(place) * exaggeration;
        let is_above = place.height_m > CLOUD_HEIGHT_M + lift;
        (is_above || !field.is_clear_around(place)).then_some(CloudFrame {
            field,
            is_detailed: reach >= DETAILED_REACH,
            is_above,
            eye,
        })
    }

    pub fn attribution(&self, now: Instant) -> Option<&str> {
        self.current(now).map(|field| field.attribution.as_str())
    }

    pub fn status(&self, now: Instant, latitude: f64, longitude: f64) -> Option<(String, bool)> {
        let field = self.field.as_ref()?;
        let valid = date_text(field.valid_at);
        if self.current(now).is_none() {
            let text = format!(
                "Nuvens escondidas: a previsão NOAA vale para {valid}, longe da hora do programa"
            );
            return Some((text, true));
        }
        let cover = field.cover.sample(latitude, longitude).unwrap_or(0.0);
        let text = format!(
            "Nuvens: {cover:.0}% do céu, cobertura da previsão NOAA de {valid}, forma e altura das nuvens ilustrativas"
        );
        Some((text, false))
    }

    fn current(&self, now: Instant) -> Option<&CloudField> {
        self.field.as_ref().filter(|field| {
            (field.valid_at.unix_seconds - now.unix_seconds).abs() <= LONGEST_FORECAST_DISTANCE_S
        })
    }
}

impl CloudField {
    fn open(data: &Path) -> Result<Option<Self>, String> {
        let folder = data.join("weather/current");
        if !folder.join("metadata.json").is_file() {
            return Ok(None);
        }
        let weather = Weather::open(&folder).map_err(|error| error.to_string())?;
        let origin = weather.metadata().origin(WeatherField::CloudCover);
        let valid_at = parse_time(origin.valid_time).ok_or_else(|| {
            format!(
                "Validade da previsão de nuvens inválida: {}",
                origin.valid_time
            )
        })?;
        let attribution = origin.attribution.to_owned();
        let cover = weather.grid(WeatherField::CloudCover).clone();
        let (width, height) = (weather.metadata().width, weather.metadata().height);
        let ground = smooth_ground(&data.join("terrain"))?;
        let texels = (0..width * height)
            .map(|index| {
                let (column, row) = (index % width, index / width);
                let percent = cover.at(column, row).unwrap_or(0.0);
                let lift = sample_ground(
                    &ground,
                    column as f64 / width as f64,
                    row as f64 / (height - 1) as f64,
                );
                [to_byte(percent / 100.0), to_byte(lift / HIGHEST_GROUND_M)]
            })
            .collect();
        Ok(Some(Self {
            cover,
            width: width as u32,
            height: height as u32,
            texels,
            pattern: pattern_with_mips(),
            valid_at,
            attribution,
        }))
    }
}

impl CloudField {
    fn ground_lift(&self, place: Geodetic) -> f64 {
        let (width, height) = (f64::from(self.width), f64::from(self.height));
        let column = ((place.longitude_deg + 180.0) / 360.0 * width).round() as usize;
        let row = ((90.0 - place.latitude_deg) / 180.0 * (height - 1.0)).round() as usize;
        let index = row * self.width as usize + column % self.width as usize;
        self.texels
            .get(index)
            .map_or(0.0, |texel| f64::from(texel[1]) / 255.0 * HIGHEST_GROUND_M)
    }

    fn is_clear_around(&self, place: Geodetic) -> bool {
        let widest = 1.0 / place.latitude_deg.to_radians().cos().max(0.05);
        let steps = -CLEAR_STEPS..=CLEAR_STEPS;
        steps.clone().all(|north| {
            steps.clone().all(|east| {
                let latitude = place.latitude_deg + f64::from(north) * CLEAR_STEP_DEG;
                let longitude = place.longitude_deg + f64::from(east) * CLEAR_STEP_DEG * widest;
                self.cover
                    .sample(latitude, longitude)
                    .is_none_or(|percent| percent < CLEAR_BELOW_PERCENT)
            })
        })
    }
}

impl CloudLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32, 2 => Float32x3, 3 => Float32, 4 => Float32x3,
            5 => Float32, 6 => Float32x3, 7 => Float32, 8 => Float32x3, 9 => Float32,
            10 => Float32
        ];
        Self {
            image_pipeline: flat_pipeline(
                factory,
                &attributes,
                "fragment_image",
                IMAGE_FORMAT.into(),
            ),
            above_pipeline: flat_pipeline(
                factory,
                &attributes,
                "fragment_main",
                wgpu::ColorTargetState {
                    format: factory.format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                },
            ),
            covered_pipeline: factory.build(PipelineSpec {
                source: include_str!("../shaders/clouds.wgsl"),
                uses_tiles: true,
                buffers: &[Some(instance_layout::<CloudView>(&attributes))],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                surface: SurfaceKind::Overlay,
            }),
            buffers: None,
            image: None,
            view: None,
        }
    }

    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        globals: &wgpu::BindGroup,
        (width, height): (u32, u32),
        frame: &CloudFrame,
    ) {
        let buffers = self
            .buffers
            .get_or_insert_with(|| CloudBuffers::new(gpu, frame.field));
        let shrink = shrink(frame.is_detailed);
        let size = (width.div_ceil(shrink), height.div_ceil(shrink));
        let image = match self.image.take() {
            Some(image) if image.size == size => image,
            _ => CloudImage::new(gpu, buffers, size),
        };
        let view =
            gpu.vertex_buffer(&[CloudView::new(frame.eye, frame.is_detailed, frame.is_above)]);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clouds"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &image.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_bind_group(0, globals, &[]);
            pass.set_pipeline(&self.image_pipeline);
            draw_shell(&mut pass, &buffers.pattern, &view, &buffers.indices);
        }
        self.image = Some(image);
        self.view = Some((view, frame.is_above));
    }

    pub fn draw_from_below(&self, pass: &mut wgpu::RenderPass) {
        self.draw(pass, &self.covered_pipeline, false);
    }

    pub fn draw_from_above(&self, pass: &mut wgpu::RenderPass, globals: &wgpu::BindGroup) {
        pass.set_bind_group(0, globals, &[]);
        self.draw(pass, &self.above_pipeline, true);
    }

    fn draw(&self, pass: &mut wgpu::RenderPass, pipeline: &wgpu::RenderPipeline, above: bool) {
        if let (Some(buffers), Some(image), Some((view, is_above))) =
            (&self.buffers, &self.image, &self.view)
            && *is_above == above
        {
            pass.set_pipeline(pipeline);
            draw_shell(pass, &image.bind_group, view, &buffers.indices);
        }
    }
}

fn draw_shell(
    pass: &mut wgpu::RenderPass,
    textures: &wgpu::BindGroup,
    view: &wgpu::Buffer,
    indices: &wgpu::Buffer,
) {
    pass.set_bind_group(1, textures, &[]);
    pass.set_vertex_buffer(0, view.slice(..));
    pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..RINGS * SEGMENTS * 6, 0, 0..1);
}

fn flat_pipeline(
    factory: &PipelineFactory,
    attributes: &[wgpu::VertexAttribute],
    fragment: &str,
    target: wgpu::ColorTargetState,
) -> wgpu::RenderPipeline {
    let source = format!(
        "{}\n{}",
        include_str!("../shaders/globals.wgsl"),
        include_str!("../shaders/clouds.wgsl")
    );
    let module = factory
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("clouds"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
    factory
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("clouds"),
            layout: Some(&factory.tile_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex_main"),
                compilation_options: Default::default(),
                buffers: &[Some(instance_layout::<CloudView>(attributes))],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(target)],
            }),
            multiview_mask: None,
            cache: None,
        })
}

impl CloudBuffers {
    fn new(gpu: &Gpu, field: &CloudField) -> Self {
        let side = PATTERN_SIZE as u32;
        let cover = field_texture(gpu, (field.width, field.height), 1, &field.texels);
        let pattern = field_texture(gpu, (side, side), side.ilog2() + 1, &field.pattern);
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("clouds"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Self {
            indices: gpu.index_buffer(&shell_indices()),
            pattern: textures(gpu, &cover, &sampler, &pattern),
            cover,
            sampler,
        }
    }
}

impl CloudImage {
    fn new(gpu: &Gpu, buffers: &CloudBuffers, size: (u32, u32)) -> Self {
        let view = gpu
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("clouds"),
                size: extent(size),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: IMAGE_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        Self {
            size,
            bind_group: textures(gpu, &buffers.cover, &buffers.sampler, &view),
            view,
        }
    }
}

fn extent((width, height): (u32, u32)) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

impl CloudView {
    fn new(eye: DVec3, is_detailed: bool, is_above: bool) -> Self {
        let round = eye * DVec3::new(1.0, 1.0, SEMI_MAJOR_AXIS_M / SEMI_MINOR_AXIS_M);
        let up = round.normalize();
        let (east, north) = up.any_orthonormal_pair();
        let height = round.length() - SEMI_MAJOR_AXIS_M;
        let horizon = |height: f64| {
            (SEMI_MAJOR_AXIS_M / (SEMI_MAJOR_AXIS_M + height.max(0.0)))
                .min(1.0)
                .acos()
        };
        let near_ground = (-height.max(0.0) / 200_000.0).exp();
        Self {
            up: up.as_vec3(),
            height: height as f32,
            east: east.as_vec3(),
            farthest_angle: (horizon(height) + horizon(CLOUD_HEIGHT_M + HIGHEST_GROUND_M)) as f32,
            north: north.as_vec3(),
            ring_power: (1.0 + 2.0 * near_ground) as f32,
            eye: eye.as_vec3(),
            detail: f32::from(u8::from(is_detailed)),
            pattern_origin: eye.rem_euclid(DVec3::splat(PATTERN_REPEAT_M)).as_vec3(),
            shrink: shrink(is_detailed) as f32,
            hidden_side: if is_above { 1.0 } else { -1.0 },
        }
    }
}

fn shrink(is_detailed: bool) -> u32 {
    if is_detailed {
        DETAILED_SHRINK
    } else {
        SIMPLE_SHRINK
    }
}

fn shell_indices() -> Vec<u32> {
    let vertex = |ring: u32, segment: u32| ring * (SEGMENTS + 1) + segment;
    (0..RINGS)
        .rev()
        .flat_map(|ring| (0..SEGMENTS).map(move |segment| (ring, segment)))
        .flat_map(|(ring, segment)| {
            let near = [vertex(ring, segment), vertex(ring, segment + 1)];
            let far = [vertex(ring + 1, segment), vertex(ring + 1, segment + 1)];
            [near[0], near[1], far[0], far[0], near[1], far[1]]
        })
        .collect()
}

fn field_texture(
    gpu: &Gpu,
    size: (u32, u32),
    mip_level_count: u32,
    texels: &[[u8; 2]],
) -> wgpu::TextureView {
    gpu.device
        .create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("clouds"),
                size: extent(size),
                mip_level_count,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: wgpu::TextureFormat::Rg8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(texels),
        )
        .create_view(&Default::default())
}

fn textures(
    gpu: &Gpu,
    cover: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    image: &wgpu::TextureView,
) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("clouds"),
        layout: &gpu.tile_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(cover),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(image),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&gpu.bare_cover),
            },
        ],
    })
}

fn to_byte(fraction: f64) -> u8 {
    (fraction.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn date_text(instant: Instant) -> String {
    let civil = instant.civil();
    format!(
        "{:02}/{:02}/{} {:02}:{:02} UTC",
        civil.day, civil.month, civil.year, civil.hour, civil.minute
    )
}

fn parse_time(text: &str) -> Option<Instant> {
    let fields: Vec<u32> = text
        .strip_suffix('Z')?
        .split(['-', 'T', ':'])
        .map(|field| field.parse().ok())
        .collect::<Option<_>>()?;
    let [year, month, day, hour, minute, _] = fields[..] else {
        return None;
    };
    let civil = CivilTime {
        year: i64::from(year),
        month,
        day,
        hour,
        minute,
    };
    let instant = Instant::from_civil(civil);
    ((1..=12).contains(&month) && instant.civil() == civil).then_some(instant)
}

fn smooth_ground(terrain: &Path) -> Result<Vec<f64>, String> {
    let store = TerrainStore::open(terrain, &PathBuf::new()).map_err(|error| error.to_string())?;
    let halves = TileId::ROOTS.map(|id| (id.bounds(), store.load(id).heightfield));
    let measured: Vec<f64> = (0..GROUND_COLUMNS * GROUND_ROWS)
        .map(|index| {
            let longitude = (index % GROUND_COLUMNS) as f64 - 180.0;
            let latitude = 90.0 - (index / GROUND_COLUMNS) as f64;
            let (bounds, heights) = &halves[usize::from(longitude >= 0.0)];
            let (column, row) = bounds.fractions(latitude, longitude);
            heights.sample(column, row).max(0.0)
        })
        .collect();
    let highest = around(&measured, |values| values.fold(0.0, f64::max));
    let average = |values: &mut dyn Iterator<Item = f64>| values.sum::<f64>() / 9.0;
    Ok(around(&around(&highest, average), average))
}

fn around(grid: &[f64], combine: impl Fn(&mut dyn Iterator<Item = f64>) -> f64) -> Vec<f64> {
    (0..grid.len())
        .map(|index| {
            let (column, row) = (index % GROUND_COLUMNS, index / GROUND_COLUMNS);
            let mut values = (0..9).map(|step| {
                let column = (column + GROUND_COLUMNS + step % 3 - 1) % GROUND_COLUMNS;
                let row = (row + step / 3).saturating_sub(1).min(GROUND_ROWS - 1);
                grid[row * GROUND_COLUMNS + column]
            });
            combine(&mut values)
        })
        .collect()
}

fn sample_ground(ground: &[f64], across: f64, down: f64) -> f64 {
    let (x, y) = (
        across * GROUND_COLUMNS as f64,
        down * (GROUND_ROWS - 1) as f64,
    );
    let (left, top) = (x as usize, (y as usize).min(GROUND_ROWS - 2));
    let (u, v) = (x - left as f64, y - top as f64);
    let at = |right: usize, below: usize| {
        ground[(top + below) * GROUND_COLUMNS + (left + right) % GROUND_COLUMNS]
    };
    (at(0, 0) * (1.0 - u) + at(1, 0) * u) * (1.0 - v) + (at(0, 1) * (1.0 - u) + at(1, 1) * u) * v
}

fn pattern_with_mips() -> Vec<[u8; 2]> {
    let puffs = evenly_spread(&pattern_layer(&[
        (4, 1.0),
        (9, 0.7),
        (19, 0.4),
        (41, 0.22),
        (83, 0.12),
    ]));
    let wisps = evenly_spread(&pattern_layer(&[
        (11, 1.0),
        (23, 0.6),
        (47, 0.35),
        (97, 0.2),
    ]));
    let mut level: Vec<[u8; 2]> = puffs
        .into_iter()
        .zip(wisps)
        .map(|(puff, wisp)| [puff, wisp])
        .collect();
    let mut texels = level.clone();
    let mut side = PATTERN_SIZE;
    while side > 1 {
        side /= 2;
        level = (0..side * side)
            .map(|index| {
                let corner = index / side * 4 * side + index % side * 2;
                let four = [corner, corner + 1, corner + 2 * side, corner + 2 * side + 1];
                [0, 1].map(|channel| {
                    let sum: u32 = four.iter().map(|at| u32::from(level[*at][channel])).sum();
                    ((sum + 2) / 4) as u8
                })
            })
            .collect();
        texels.extend(&level);
    }
    texels
}

fn pattern_layer(octaves: &[(usize, f64)]) -> Vec<f64> {
    let mut layer = vec![0.0; PATTERN_SIZE * PATTERN_SIZE];
    for (cells, weight) in octaves {
        let puffs = Puffs::new(*cells);
        for (index, value) in layer.iter_mut().enumerate() {
            let x = (index % PATTERN_SIZE) as f64 / PATTERN_SIZE as f64;
            let y = (index / PATTERN_SIZE) as f64 / PATTERN_SIZE as f64;
            *value += weight * puffs.at(x, y);
        }
    }
    layer
}

fn evenly_spread(layer: &[f64]) -> Vec<u8> {
    let mut order: Vec<usize> = (0..layer.len()).collect();
    order.sort_by(|a, b| layer[*a].total_cmp(&layer[*b]));
    let mut spread = vec![0; layer.len()];
    for (rank, index) in order.into_iter().enumerate() {
        spread[index] = (rank * 256 / layer.len()) as u8;
    }
    spread
}

struct Puffs {
    cells: usize,
    centers: Vec<(f64, f64, f64)>,
}

impl Puffs {
    fn new(cells: usize) -> Self {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64 ^ cells as u64;
        let mut random = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1_u64 << 53) as f64
        };
        let centers = (0..cells * cells)
            .map(|_| (random(), random(), 0.45 + 0.55 * random()))
            .collect();
        Self { cells, centers }
    }

    fn at(&self, x: f64, y: f64) -> f64 {
        let (x, y) = (x * self.cells as f64, y * self.cells as f64);
        let (column, row) = (x as usize, y as usize);
        let mut height: f64 = 0.0;
        for step in 0..9 {
            let (right, down) = (step % 3, step / 3);
            let near_column = (column + self.cells + right - 1) % self.cells;
            let near_row = (row + self.cells + down - 1) % self.cells;
            let (center_x, center_y, size) = self.centers[near_row * self.cells + near_column];
            let across = column as f64 + right as f64 - 1.0 + center_x - x;
            let along = row as f64 + down as f64 - 1.0 + center_y - y;
            let inside = 1.0 - (across * across + along * along) / (size * size);
            height = height.max(size * inside.max(0.0).sqrt());
        }
        height
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    fn at(day: u32, hour: u32) -> Instant {
        Instant::from_civil(CivilTime {
            year: 2026,
            month: 12,
            day,
            hour,
            minute: 0,
        })
    }

    fn data(percent: i16) -> CloudData {
        let folder =
            std::env::temp_dir().join(format!("earth-clouds-{}-{percent}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut encoder, &percent.to_le_bytes().repeat(4)).unwrap();
        std::fs::write(folder.join("field.bin"), encoder.finish().unwrap()).unwrap();
        let fields: Vec<String> = WeatherField::ALL
            .iter()
            .map(|field| {
                format!(
                    r#""{}":{{"file":"field.bin","unit":"%","scale":1.0,"offset":0.0}}"#,
                    field.key()
                )
            })
            .collect();
        let metadata = format!(
            r#"{{"source":"s","attribution":"NOAA","valid_time":"2026-12-24T21:00:00Z","width":2,"height":2,"encoding":"zlib-i16le","missing_value":-32768,"fields":{{{}}}}}"#,
            fields.join(",")
        );
        std::fs::write(folder.join("metadata.json"), metadata).unwrap();
        let weather = Weather::open(&folder).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        CloudData {
            field: Some(CloudField {
                cover: weather.grid(WeatherField::CloudCover).clone(),
                width: 2,
                height: 2,
                texels: Vec::new(),
                pattern: Vec::new(),
                valid_at: parse_time("2026-12-24T21:00:00Z").unwrap(),
                attribution: "NOAA".to_owned(),
            }),
            incoming: channel().1,
            is_loading: false,
            problem: None,
        }
    }

    fn show(clouds: &CloudData, now: Instant, reach: f64) -> Option<CloudFrame<'_>> {
        clouds.frame(now, DVec3::X * (SEMI_MAJOR_AXIS_M + 50.0), 1.0, reach)
    }

    #[test]
    fn clear_sky_is_not_drawn_and_height_tells_the_side() {
        assert!(show(&data(0), at(24, 21), 1.0).is_none());
        let clouds = data(40);
        let is_above = |height: f64| {
            let eye = DVec3::X * (SEMI_MAJOR_AXIS_M + height);
            clouds.frame(at(24, 21), eye, 1.0, 1.0).unwrap().is_above
        };
        assert!(!is_above(1_000.0) && is_above(2_000.0));
    }

    #[test]
    fn clouds_are_only_shown_near_the_forecast_time() {
        let clouds = data(63);
        assert!(show(&clouds, at(24, 21), 1.0).is_some());
        assert!(show(&clouds, at(25, 0), 1.0).is_some());
        assert!(show(&clouds, at(25, 1), 1.0).is_none());
        assert!(show(&clouds, at(24, 12), 1.0).is_none());
        assert!(clouds.attribution(at(24, 12)).is_none());
        let (text, is_warning) = clouds.status(at(24, 21), 0.0, 0.0).unwrap();
        assert!(text.contains("63%") && text.contains("24/12/2026 21:00 UTC") && !is_warning);
        let (text, is_warning) = clouds.status(at(26, 12), 0.0, 0.0).unwrap();
        assert!(text.contains("escondidas") && is_warning);
    }

    #[test]
    fn lower_quality_reduces_detail() {
        let clouds = data(10);
        let is_detailed = |reach| show(&clouds, at(24, 21), reach).unwrap().is_detailed;
        assert!(!is_detailed(0.4) && !is_detailed(0.5));
        assert!(is_detailed(1.0) && is_detailed(2.0));
    }

    #[test]
    fn pattern_covers_exactly_the_requested_fraction() {
        let texels = pattern_with_mips();
        let base = &texels[..PATTERN_SIZE * PATTERN_SIZE];
        for channel in [0, 1] {
            for cover in [0.1, 0.35, 0.8] {
                let threshold = (256.0 * (1.0 - cover)) as u8;
                let covered = base.iter().filter(|t| t[channel] >= threshold).count();
                let fraction = covered as f64 / base.len() as f64;
                assert!((fraction - cover).abs() < 0.005, "{fraction} {cover}");
            }
        }
        assert_eq!(texels.len(), (PATTERN_SIZE * PATTERN_SIZE * 4 - 1) / 3);
    }

    #[test]
    fn pattern_repeats_without_a_seam() {
        let puffs = Puffs::new(9);
        for step in 0..50 {
            let along = f64::from(step) / 50.0;
            assert!((puffs.at(0.0, along) - puffs.at(1.0 - 1e-9, along)).abs() < 1e-3);
            assert!((puffs.at(along, 0.0) - puffs.at(along, 1.0 - 1e-9)).abs() < 1e-3);
        }
    }

    #[test]
    fn invalid_forecast_times_are_rejected() {
        assert_eq!(parse_time("2026-12-24T21:00:00Z"), Some(at(24, 21)));
        for text in [
            "",
            "2026-12-24",
            "2026-13-01T00:00:00Z",
            "2026-12-24T21:00:00",
        ] {
            assert_eq!(parse_time(text), None, "{text}");
        }
    }

    #[test]
    fn shell_reaches_the_horizon_from_any_height() {
        let angle = |height: f64| {
            let eye = DVec3::X * (SEMI_MAJOR_AXIS_M + height);
            f64::from(CloudView::new(eye, true, false).farthest_angle)
        };
        assert!(angle(2.0) * SEMI_MAJOR_AXIS_M > 135_000.0);
        assert!(angle(400_000.0) > angle(2.0));
        assert!(angle(1.0e9) < TAU / 3.0);
    }
}
