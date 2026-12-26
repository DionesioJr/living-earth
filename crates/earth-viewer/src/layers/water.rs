mod near;
mod ocean;
mod reflection;
mod region;
#[cfg(test)]
mod shader_tests;

use std::f64::consts::TAU;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use earth_core::data_file::DataError;
use earth_core::geodesy::Geodetic;
use earth_core::lod::DrawTile;
use earth_core::water_layer::{WaterAtlas, WaterImage, WaterName};
use earth_core::waves::{
    CASCADE_LENGTHS_M, WAVE_COUNT, pierson_moskowitz_significant_height_m, pierson_moskowitz_waves,
};
use glam::{DVec3, Vec4};

use self::near::NearWater;
use self::ocean::{Ocean, SeaSurface};
use self::reflection::{Reflection, Shore};
use self::region::Region;

use super::terrain::TerrainLayer;
use super::tiles::{TileBatch, TileMesh, tile_buffers, tile_pipeline};
use super::weather::WeatherData;
use super::{
    DEPTH_FORMAT, PipelineFactory, SAMPLES, SurfaceKind, instance_layout, shadows, vertex_layout,
};
use crate::format;
use crate::names::{NameStyle, NamedPoint};
use crate::renderer::Gpu;

pub use self::ocean::Waves;
pub use self::reflection::Targets;

pub const CREDIT: &str = "Ondas simuladas a partir do FFT-Ocean, (c) 2020 Ivan Pensionerov, licença MIT; cor da água do Recife: Copernicus Sentinel-2 modificado (2024 a 2026); arrecifes: © colaboradores do OpenStreetMap";

const WAVES_SEEN_BELOW_M: f64 = 3_000.0;
const WAVES_SIMULATED_BELOW_M: f64 = 20_000.0;
const FINE_WAVES_FROM_REACH: f64 = 0.75;
const TIME_LOOP_S: f64 = 1_000.0;
const WIND_STEP_M_S: f64 = 0.25;
const WIND_STEP_DEG: f64 = 5.0;
const ANCHOR_DEGREES: f64 = 0.25;
const FARTHEST_NAME_M: f64 = 4.0e7;
const REACH_PER_RANK: f64 = 0.55;

pub struct WaterData {
    pub atlas: Arc<WaterAtlas>,
    weather: WeatherData,
    seconds: f64,
    elapsed: f64,
    names: Vec<NamedPoint>,
    incoming_names: Receiver<Vec<WaterName>>,
}

pub struct SeaState {
    pub line: String,
    pub attribution: String,
}

impl WaterData {
    pub fn open(data: &Path) -> Result<Self, DataError> {
        let atlas = WaterAtlas::open(
            &data.join("rivers"),
            &data.join("water"),
            &data.join("regions"),
        )?;
        let atlas = Arc::new(atlas);
        let (sender, incoming_names) = channel();
        let reader = atlas.clone();
        thread::spawn(move || sender.send(reader.names()));
        Ok(Self {
            names: Vec::new(),
            incoming_names,
            atlas,
            weather: WeatherData::open(&data.join("weather/current"))?,
            seconds: 0.0,
            elapsed: 0.0,
        })
    }

    pub fn names(&self) -> &[NamedPoint] {
        &self.names
    }

    pub fn advance(&mut self, seconds: f64) {
        if let Ok(names) = self.incoming_names.try_recv() {
            self.names = names.into_iter().map(water_name).collect();
        }
        self.seconds += seconds;
        self.elapsed = seconds;
    }

    pub fn is_animated(&self, eye: Geodetic) -> bool {
        eye.height_m < WAVES_SEEN_BELOW_M
    }

    pub fn waves(&self, eye: Geodetic, eye_ecef: DVec3, reach: f64) -> Waves {
        let Some((wind, _, _)) = self.weather.wind(eye.latitude_deg, eye.longitude_deg) else {
            return Waves::default();
        };
        let snap = |value: f64, step: f64| (value / step).round() * step;
        let anchor = Geodetic::new(
            snap(eye.latitude_deg, ANCHOR_DEGREES),
            snap(eye.longitude_deg, ANCHOR_DEGREES),
            0.0,
        );
        let frame = anchor.enu_frame();
        let offset = eye_ecef - frame.origin;
        let sway = pierson_moskowitz_waves(wind.speed_m_s(), wind.blowing_from_deg());
        let vectors = sway.map_or([Vec4::ZERO; WAVE_COUNT], |waves| {
            waves.map(|wave| {
                let (sin, cos) = wave.toward_deg.to_radians().sin_cos();
                let number = TAU / wave.length_m;
                let vector = (frame.east * sin + frame.north * cos) * number;
                let phase =
                    (vector.dot(offset) - number * wave.speed_m_s * self.seconds).rem_euclid(TAU);
                vector.as_vec3().extend(phase as f32)
            })
        });
        let sea = SeaSurface {
            wind_speed_m_s: snap(wind.speed_m_s(), WIND_STEP_M_S) as f32,
            wind_from_deg: snap(wind.blowing_from_deg(), WIND_STEP_DEG) as f32,
            east: frame.east.as_vec3(),
            north: frame.north.as_vec3(),
            offsets: CASCADE_LENGTHS_M.map(|length| {
                [frame.east, frame.north]
                    .map(|axis| (axis.dot(offset) / length).rem_euclid(1.0) as f32)
            }),
            elapsed: self.elapsed as f32,
            cascades: if reach < FINE_WAVES_FROM_REACH { 2 } else { 3 },
        };
        Waves {
            vectors,
            amplitude_m: sway.map_or(0.0, |waves| (waves[0].height_m / 2.0) as f32),
            sea: (eye.height_m < WAVES_SIMULATED_BELOW_M).then_some(sea),
            time: (self.seconds % TIME_LOOP_S) as f32,
        }
    }

    pub fn sea_state(&self, latitude: f64, longitude: f64) -> Option<SeaState> {
        let (wind, valid_time, attribution) = self.weather.wind(latitude, longitude)?;
        let speed = wind.speed_m_s();
        let height = format::number(pierson_moskowitz_significant_height_m(speed), 1);
        let speed = format::number(speed * 3.6, 0);
        let when = valid_time.replace('T', " ").replace(":00Z", " UTC");
        Some(SeaState {
            line: format!(
                "Ondas: cerca de {height} m, estimadas pelo vento de {speed} km/h (previsão para {when})"
            ),
            attribution: attribution.to_owned(),
        })
    }
}

fn water_name(water: WaterName) -> NamedPoint {
    let (priority, reach_m) = if water.is_regional {
        (8, (water.length_m * 10.0).clamp(3_000.0, 60_000.0))
    } else {
        let priority = water.rank + 3;
        (
            priority,
            FARTHEST_NAME_M * REACH_PER_RANK.powi(priority as i32),
        )
    };
    NamedPoint::new(
        &water.name,
        water.point,
        priority,
        reach_m,
        NameStyle::Water,
    )
}

impl Gpu {
    pub fn water_texture(&self, image: &WaterImage) -> wgpu::TextureView {
        let side = image.size as u32;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tile water"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            mip_level_count: image.mips.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: wgpu::TextureFormat::Rg8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, texels) in (0_u32..).zip(&image.mips) {
            let side = side >> level;
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                texels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 2),
                    rows_per_image: Some(side),
                },
                wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
            );
        }
        texture.create_view(&Default::default())
    }
}

const REFLECTION_GONE_ABOVE_M: f64 = 1_500.0;
const REFLECTION_FADES_ABOVE_M: f64 = 500.0;
const NEAR_WAVES_BELOW_M: f64 = 120.0;

pub struct WaterView<'a> {
    pub eye: Geodetic,
    pub sea_level: f64,
    pub sea: f64,
    pub near: f64,
    pub tiles: &'a [(&'a TileMesh, DrawTile)],
    pub waves: &'a Waves,
}

pub struct WaterLayer {
    pipeline: wgpu::RenderPipeline,
    near_pipeline: wgpu::RenderPipeline,
    reflect_far: wgpu::RenderPipeline,
    reflect_near: wgpu::RenderPipeline,
    terrain: TerrainLayer,
    ocean: Ocean,
    region: Region,
    near: NearWater,
    reflection: Reflection,
    fade: f64,
}

const SOURCE: &str = concat!(
    include_str!("../shaders/tile.wgsl"),
    include_str!("../shaders/water_surface.wgsl"),
    include_str!("../shaders/ocean_surface.wgsl"),
    include_str!("../shaders/water_color.wgsl"),
    include_str!("../shaders/inland_water.wgsl"),
    include_str!("../shaders/sea.wgsl"),
    include_str!("../shaders/near_water.wgsl"),
    include_str!("../shaders/water_reflection.wgsl")
);

impl WaterLayer {
    pub fn new(factory: &PipelineFactory, gpu: &Gpu, globals: &wgpu::BindGroupLayout) -> Self {
        let region = Region::new(gpu);
        let ocean = Ocean::new(gpu, &region);
        let reflection = Reflection::new(gpu, factory.format, globals);
        let layouts = [Some(globals), Some(&gpu.tile_layout), Some(&ocean.layout)];
        let pipeline_layout = |layouts: &[Option<&wgpu::BindGroupLayout>]| {
            factory
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("sea"),
                    bind_group_layouts: layouts,
                    immediate_size: 0,
                })
        };
        let with_ocean = PipelineFactory {
            device: factory.device,
            format: factory.format,
            globals_layout: factory.globals_layout.clone(),
            globals_size: factory.globals_size,
            casts: false,
            space_layout: factory.space_layout.clone(),
            tile_layout: pipeline_layout(&layouts),
        };
        let module = factory
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("near water"),
                source: wgpu::ShaderSource::Wgsl(
                    [
                        include_str!("../shaders/globals.wgsl"),
                        include_str!("../shaders/atmosphere.wgsl"),
                        include_str!("../shaders/sky_view.wgsl"),
                        shadows::RECEIVE,
                        SOURCE,
                    ]
                    .join("\n")
                    .into(),
                ),
            });
        let reflecting =
            pipeline_layout(&[layouts[0], layouts[1], layouts[2], Some(&reflection.layout)]);
        let near_layout = pipeline_layout(&layouts);
        let ring = wgpu::vertex_attr_array![0 => Float32x2];
        let placed = wgpu::vertex_attr_array![1 => Float32x4];
        let ring_buffers = [
            Some(vertex_layout::<[f32; 2]>(&ring)),
            Some(instance_layout::<[f32; 4]>(&placed)),
        ];
        let surface = |entry: &str, layout, buffers: &[_], is_reflection: bool| {
            factory
                .device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("water"),
                    layout: Some(layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        buffers,
                    },
                    primitive: wgpu::PrimitiveState {
                        cull_mode: (entry == "vertex_main").then_some(wgpu::Face::Back),
                        ..Default::default()
                    },
                    depth_stencil: (!is_reflection).then(|| wgpu::DepthStencilState {
                        format: DEPTH_FORMAT,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(wgpu::CompareFunction::Greater),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: wgpu::MultisampleState {
                        count: if is_reflection { 1 } else { SAMPLES },
                        ..Default::default()
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some(if is_reflection {
                            "reflect_main"
                        } else {
                            "fragment_main"
                        }),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: factory.format,
                            blend: (!is_reflection)
                                .then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
        };
        Self {
            pipeline: tile_pipeline(&with_ocean, SOURCE, SurfaceKind::Overlay),
            near_pipeline: surface("near_main", &near_layout, &ring_buffers, false),
            reflect_far: surface("vertex_main", &reflecting, &tile_buffers(), true),
            reflect_near: surface("near_main", &reflecting, &ring_buffers, true),
            terrain: TerrainLayer::new(&with_ocean),
            ocean,
            region,
            near: NearWater::new(gpu),
            reflection,
            fade: 0.0,
        }
    }

    pub fn prepare(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, waves: &Waves) {
        self.ocean.prepare(gpu, encoder, waves);
    }

    pub fn place(&mut self, gpu: &Gpu, view: &WaterView) {
        let above_sea = view.eye.height_m - view.sea_level;
        let is_complete = view.waves.sea.is_some() && view.sea >= 1.0;
        let has_relief = is_complete && above_sea < NEAR_WAVES_BELOW_M;
        self.region.write(
            gpu,
            view.eye,
            above_sea,
            if has_relief { near::RADIUS_M } else { 0.0 },
        );
        self.near
            .place(gpu, has_relief.then_some(view.eye), view.tiles);
        let fading = (above_sea - REFLECTION_FADES_ABOVE_M)
            / (REFLECTION_GONE_ABOVE_M - REFLECTION_FADES_ABOVE_M);
        self.fade = if is_complete {
            1.0 - fading.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn reflecting_scene(
        &mut self,
        gpu: &Gpu,
        view: &WaterView,
        size: (u32, u32),
    ) -> Option<wgpu::TextureView> {
        if self.fade <= 0.0 {
            return None;
        }
        let axes = view.eye.enu_frame();
        let [east_m, north_m] = region::offset_in_region_m(view.eye);
        self.reflection.write(
            gpu,
            reflection::Frame {
                near: view.near as f32,
                width: size.0 as f32,
                height: size.1 as f32,
                fade: self.fade as f32,
            },
            Shore {
                east: axes
                    .east
                    .as_vec3()
                    .extend((view.eye.height_m - view.sea_level) as f32)
                    .into(),
                north: axes.north.as_vec3().extend(0.0).into(),
                origin: [east_m, north_m, view.waves.time, 0.0],
            },
        );
        Some(self.reflection.scene(gpu, size))
    }

    pub fn reflect(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        globals: &wgpu::BindGroup,
        batch: &TileBatch,
        targets: &Targets,
    ) {
        let group = self.reflection.group(gpu, targets);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("water reflection"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: targets.target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        self.reflection.finish(&mut pass, globals, &group);
        pass.set_bind_group(0, globals, &[]);
        pass.set_bind_group(2, &self.ocean.group, &[]);
        pass.set_bind_group(3, &group, &[]);
        pass.set_pipeline(&self.reflect_far);
        batch.draw_ocean(&mut pass);
        pass.set_pipeline(&self.reflect_near);
        self.near.draw(&mut pass, batch.tiles());
    }

    pub fn draw_ground(&self, pass: &mut wgpu::RenderPass, batch: &TileBatch) {
        pass.set_bind_group(2, &self.ocean.group, &[]);
        self.terrain.draw(pass, batch);
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass, batch: &TileBatch) {
        pass.set_bind_group(2, &self.ocean.group, &[]);
        pass.set_pipeline(&self.near_pipeline);
        self.near.draw(pass, batch.tiles());
        pass.set_pipeline(&self.pipeline);
        batch.draw_ocean(pass);
    }
}
