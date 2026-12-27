use bytemuck::{Pod, Zeroable};
use earth_core::lod::DrawTile;
use earth_core::waves::WAVE_COUNT;
use glam::{DVec3, Mat4, Vec3, Vec4};
use wgpu::util::DeviceExt;
use wgpu_text::glyph_brush::ab_glyph::FontArc;
use wgpu_text::glyph_brush::{HorizontalAlign, Layout, Section, Text, VerticalAlign};
use wgpu_text::{BrushBuilder, TextBrush};

#[cfg(test)]
mod globals_tests;
#[cfg(test)]
mod light_probe_tests;

use crate::camera::{Pose, VERTICAL_FOV};
use crate::ground_rings::GroundFrame;
use crate::ground_surface::GroundSurface;
use crate::layers::airports::AirportPavement;
use crate::layers::ambient_occlusion::OcclusionView;
use crate::layers::bodies::{BodyInstance, BodyLayer};
use crate::layers::buildings::{BuildingBlock, BuildingLayer};
use crate::layers::city_details::CityDetailsBlock;
use crate::layers::clouds::{CloudFrame, CloudScene, CloudShade};
use crate::layers::facades::FacadeView;
use crate::layers::ground_plants::PlantView;
use crate::layers::lamps::LampUniform;
use crate::layers::orbits::{LineVertex, OrbitLayer};
use crate::layers::railways::RailwayBlock;
use crate::layers::remarkable::RemarkableBlock;
use crate::layers::shadows::{self, ShadowMaps, ShadowScene};
use crate::layers::sky::{self, AirInput, AirUniform, LightUniform, SkyLayer, SkyLuts, air};
use crate::layers::snow::{SnowFrame, SnowTexture};
use crate::layers::stars::{StarFrame, StarLayer};
use crate::layers::streets::{StreetDetail, StreetLayer, StreetRibbons};
use crate::layers::tiles::{TileGrids, TileMesh};
use crate::layers::upscaling::Upscaling;
use crate::layers::vegetation::{TreeCluster, TreeView};
use crate::layers::water::{Targets, WaterLayer, WaterView, Waves};
use crate::layers::world_roads::RoadLines;
use crate::layers::{PipelineFactory, attachments};
use crate::pass_times::{self, PassTimes};
use crate::startup::extras::{Extras, Kit};
use crate::startup::progress::{Progress, Step};
use crate::stats;
use crate::visibility::hidden::HiddenCells;
use crate::visibility::{Sight, frustum_normals};

const MIN_VISIBLE_AMOUNT: f64 = 0.004;
const SAMPLED_TEXTURES: u32 = 24;
const FONT_PATHS: [&str; 5] = [
    "C:/Windows/Fonts/segoeui.ttf",
    "C:/Windows/Fonts/arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_projection: Mat4,
    sun_direction: Vec4,
    relief_light: Vec4,
    camera_up: Vec4,
    camera_right: Vec4,
    camera_forward: Vec4,
    local_up: Vec4,
    haze: Vec4,
    exaggeration: f32,
    pixels_per_radian: f32,
    sea_level: f32,
    wave_amplitude: f32,
    moon: Vec4,
    waves: [Vec4; WAVE_COUNT],
    snow: Vec4,
    air: AirUniform,
    light: LightUniform,
    lamps: LampUniform,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Anchor {
    TopLeft,
    BottomLeft,
    BottomRight,
    BottomCenter,
}

#[derive(Clone, Copy)]
pub struct Panel {
    pub area: [f64; 4],
    pub color: [f32; 4],
}

pub struct Label {
    pub text: String,
    pub position: (f32, f32),
    pub size: f32,
    pub color: [f32; 4],
    pub anchor: Anchor,
}

pub struct Environment {
    pub sun_direction: DVec3,
    pub uses_real_sun: bool,
    pub daylight: f64,
    pub sky: f64,
    pub is_underwater: bool,
    pub sea: f64,
    pub sea_level: f64,
    pub haze_color: Vec3,
    pub haze_density: f64,
    pub background: Vec3,
    pub moon: Vec4,
    pub waves: Waves,
    pub physical_sky: Option<f64>,
    pub light: sky::Light,
}

pub struct Frame<'a> {
    pub render_scale: f64,
    pub pose: Pose,
    pub near: f64,
    pub environment: Environment,
    pub stars: Option<StarFrame<'a>>,
    pub clouds: Option<CloudFrame<'a>>,
    pub snow: Option<SnowFrame<'a>>,
    pub ground: GroundFrame,
    pub exaggeration: f64,
    pub occlusion: Option<f64>,
    pub tiles: Vec<(&'a TileMesh, DrawTile)>,
    pub airports: Vec<&'a AirportPavement>,
    pub streets: Vec<&'a StreetRibbons>,
    pub world_roads: Vec<&'a RoadLines>,
    pub buildings: Vec<&'a BuildingBlock>,
    pub facades: FacadeView<'a>,
    pub city_details: Vec<&'a CityDetailsBlock>,
    pub railways: Vec<&'a RailwayBlock>,
    pub remarkable: Vec<&'a RemarkableBlock>,
    pub vegetation: Vec<&'a TreeCluster>,
    pub plants: PlantView<'a>,
    pub shadows: Option<ShadowScene<'a>>,
    pub bodies: Vec<BodyInstance>,
    pub overlays: Vec<BodyInstance>,
    pub lines: Vec<LineVertex>,
    pub labels: Vec<Label>,
    pub panels: Vec<Panel>,
}

#[derive(Clone)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_name: String,
    pub tile_layout: wgpu::BindGroupLayout,
    pub tile_sampler: wgpu::Sampler,
    pub bare_cover: wgpu::TextureView,
}

pub struct Renderer {
    pub updates_only: bool,
    globals: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    shadow_maps: ShadowMaps,
    snow: SnowTexture,
    ground: GroundSurface,
    sky: SkyLayer,
    stars: StarLayer,
    cloud_shade: CloudShade,
    water: WaterLayer,
    streets: StreetLayer,
    buildings: BuildingLayer,
    extras: Extras,
    bodies: BodyLayer,
    orbits: OrbitLayer,
    panel_pipeline: wgpu::RenderPipeline,
    grids: TileGrids,
    text: TextBrush<FontArc>,
    format: wgpu::TextureFormat,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    upscaling: Upscaling,
    pub times: Option<PassTimes>,
    hidden: HiddenCells,
    width: u32,
    height: u32,
}

impl Gpu {
    pub async fn request(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'static>>,
    ) -> Result<(Self, wgpu::Adapter), String> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                ..Default::default()
            })
            .await
            .map_err(|error| format!("Nenhuma placa de vídeo compatível encontrada: {error}"))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                required_features: adapter.features()
                    & if pass_times::is_wanted() {
                        wgpu::Features::PIPELINE_CACHE | pass_times::FEATURES
                    } else {
                        wgpu::Features::PIPELINE_CACHE
                    },
                required_limits: wgpu::Limits {
                    max_sampled_textures_per_shader_stage: adapter
                        .limits()
                        .max_sampled_textures_per_shader_stage
                        .min(SAMPLED_TEXTURES),
                    ..Default::default()
                },
                ..Default::default()
            })
            .await
            .map_err(|error| format!("Não foi possível iniciar a placa de vídeo: {error}"))?;
        let tile_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tile"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let tile_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tile"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let bare_cover = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("bare ground cover"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let gpu = Self {
            bare_cover,
            tile_layout,
            tile_sampler,
            device,
            queue,
            adapter_name: adapter.get_info().name,
        };
        Ok((gpu, adapter))
    }

    pub fn vertex_buffer<T: Pod>(&self, contents: &[T]) -> wgpu::Buffer {
        self.buffer(bytemuck::cast_slice(contents), wgpu::BufferUsages::VERTEX)
    }

    pub fn index_buffer(&self, indices: &[u32]) -> wgpu::Buffer {
        self.buffer(bytemuck::cast_slice(indices), wgpu::BufferUsages::INDEX)
    }

    fn buffer(&self, contents: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
    }
}

impl Renderer {
    pub fn new(
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let mut renderer = Self::essential(gpu, format, (width, height), &Progress::default())?;
        renderer.extras.finish_all()?;
        Ok(renderer)
    }

    pub fn essential(
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        (width, height): (u32, u32),
        progress: &Progress,
    ) -> Result<Self, String> {
        let device = &gpu.device;
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_luts = SkyLuts::new(device);
        let [sky_view, sky_sampler, transmittance, multiple] = SkyLuts::layout_entries();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                sky_view,
                sky_sampler,
                transmittance,
                multiple,
            ]
            .into_iter()
            .chain(shadows::layout_entries())
            .chain(GroundSurface::layout_entries())
            .chain(CloudShade::layout_entries())
            .collect::<Vec<_>>(),
        });
        let snow = SnowTexture::empty(gpu);
        let cloud_shade = CloudShade::new(device);
        let ground = GroundSurface::new(gpu);
        let shadow_texture = ShadowMaps::texture(device);
        let shadow_maps = ShadowMaps::new(device, &shadow_texture);
        let size = size_of::<Globals>() as u64;
        let factory = PipelineFactory::new(device, format, &layout, &gpu.tile_layout, size);
        let kit = Kit {
            gpu: gpu.clone(),
            format,
            layout: layout.clone(),
            globals: globals.clone(),
            globals_size: size,
            sky: sky_luts.clone(),
            ground: ground.clone(),
            cloud_shade: cloud_shade.clone(),
            shadow_texture,
            shadow_maps: shadow_maps.clone(),
        };
        let (water, streets, buildings) = std::thread::scope(|scope| {
            let water = scope.spawn(|| {
                let water = WaterLayer::new(&factory, gpu, &layout);
                progress.finish(Step::Terrain);
                water
            });
            let streets = scope.spawn(|| {
                let streets = StreetLayer::new(&factory, gpu);
                progress.finish(Step::Streets);
                streets
            });
            let buildings = BuildingLayer::new(&factory, gpu);
            progress.finish(Step::Buildings);
            (water.join(), streets.join(), buildings)
        });
        let sky = SkyLayer::new(&factory, sky_luts);
        let (color, depth) = attachments(device, format, width, height);
        let bind_group = globals_group(
            device,
            &layout,
            &globals,
            &snow,
            &shadow_maps,
            &sky,
            (&ground, &cloud_shade),
        );
        let water = water.map_err(|_| "Não foi possível preparar a água".to_owned())?;
        let extras = Extras::new(&kit, buildings.facades_layout(), water.layouts());
        let renderer = Self {
            updates_only: false,
            globals,
            layout,
            bind_group,
            shadow_maps,
            snow,
            ground,
            sky,
            stars: StarLayer::new(&factory),
            cloud_shade,
            water,
            streets: streets.map_err(|_| "Não foi possível preparar as ruas".to_owned())?,
            buildings,
            extras,
            bodies: BodyLayer::new(&factory),
            orbits: OrbitLayer::new(&factory),
            panel_pipeline: panel_pipeline(device, format),
            grids: TileGrids::new(device),
            text: BrushBuilder::using_font(load_font()?).build(device, width, height, format),
            format,
            color,
            depth,
            upscaling: Upscaling::new(device, format, (width, height)),
            times: PassTimes::new(gpu),
            hidden: HiddenCells::new(&factory, gpu),
            width,
            height,
        };
        progress.finish(Step::SkyAndText);
        Ok(renderer)
    }

    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        (self.color, self.depth) = attachments(&gpu.device, self.format, width, height);
        self.text
            .resize_view(width as f32, height as f32, &gpu.queue);
        (self.width, self.height) = (width, height);
        self.upscaling.reset((width, height));
    }

    pub fn size(&self) -> (f64, f64) {
        (f64::from(self.width), f64::from(self.height))
    }

    pub fn hidden_groups(&self) -> (usize, usize) {
        self.hidden.summary()
    }

    pub fn clouds_converged(&self) -> bool {
        self.extras
            .clouds
            .get()
            .is_none_or(|clouds| clouds.is_converged())
    }

    pub fn restart_clouds(&mut self) {
        if let Some(clouds) = self.extras.clouds.get_mut() {
            clouds.restart();
        }
    }

    pub fn pixels_per_radian(&self) -> f64 {
        f64::from(self.height) / (2.0 * (VERTICAL_FOV / 2.0).tan())
    }

    pub fn render(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::TextureView,
        frame: &Frame,
    ) -> Result<(), String> {
        self.extras.advance(frame)?;
        if let Some(relief) = self.extras.relief.get() {
            self.buildings.relieve_with(relief);
        }
        if let Some(sea) = self.extras.sea.get() {
            self.water.complete_with(sea);
        }
        let aspect = self.width as f32 / self.height as f32;
        let environment = &frame.environment;
        let pose = &frame.pose;
        let tan_half_height = (VERTICAL_FOV / 2.0).tan() as f32;
        let relief_light = pose.up * 0.75 - pose.right * 0.75 - pose.forward * 0.55;
        let display = (self.width, self.height);
        if self.upscaling.fit(&gpu.device, display, frame.render_scale) {
            let (width, height) = self.upscaling.size();
            (self.color, self.depth) = attachments(&gpu.device, self.format, width, height);
        }
        let size = self.upscaling.size();
        let air = air(&AirInput {
            eye: pose.eye,
            height_m: pose.geodetic.height_m,
            up: pose.geodetic.up(),
            forward: pose.forward,
            screen_up: pose.up,
            sun: environment.sun_direction,
            uses_real_sun: environment.uses_real_sun,
            artificial_sun: relief_light.normalize(),
            moon: environment.moon.truncate().as_dvec3(),
            moon_light: f64::from(environment.moon.w),
            exposure: environment.light.exposure,
            haze_density: environment.haze_density,
            reach: environment.physical_sky,
        });
        let haze_radiance = if environment.is_underwater {
            environment.haze_color.map(|c| -(1.0 - c.min(0.99)).ln())
                / environment.light.exposure as f32
        } else {
            sky::horizon_radiance(
                environment.sun_direction,
                pose.geodetic.up(),
                environment.uses_real_sun,
            )
            .as_vec3()
        };
        let globals = Globals {
            view_projection: view_projection(pose, frame.near, aspect),
            sun_direction: environment
                .sun_direction
                .as_vec3()
                .extend(f32::from(u8::from(environment.uses_real_sun))),
            relief_light: relief_light
                .normalize()
                .as_vec3()
                .extend(environment.daylight as f32),
            camera_up: pose.up.as_vec3().extend(tan_half_height),
            camera_right: pose.right.as_vec3().extend(tan_half_height * aspect),
            camera_forward: pose.forward.as_vec3().extend(environment.sky as f32),
            local_up: pose.geodetic.up().as_vec3().extend(environment.sea as f32),
            haze: haze_radiance.extend(environment.haze_density as f32),
            exaggeration: frame.exaggeration as f32,
            pixels_per_radian: (self.pixels_per_radian() * f64::from(size.1)
                / f64::from(self.height)) as f32,
            sea_level: environment.sea_level as f32,
            wave_amplitude: environment.waves.amplitude_m,
            moon: environment.moon,
            waves: environment.waves.vectors,
            snow: frame.snow.as_ref().map_or(Vec4::ZERO, SnowFrame::amounts),
            air: air.uniform,
            light: LightUniform::new(
                environment.light,
                f64::from(environment.moon.w),
                pose.geodetic.height_m,
                sky::space_share(pose.geodetic.height_m),
            ),
            lamps: LampUniform::gather(
                frame
                    .city_details
                    .iter()
                    .filter(|_| environment.uses_real_sun && frame.occlusion.is_some())
                    .flat_map(|block| block.lamps(frame.exaggeration)),
                pose.eye,
                pose.geodetic.up(),
                pose.forward,
                pose.geodetic.up().dot(environment.sun_direction),
            ),
        };
        if let Some(snow) = &frame.snow
            && self.snow.load(gpu, snow)
        {
            self.bind_group = globals_group(
                &gpu.device,
                &self.layout,
                &self.globals,
                &self.snow,
                &self.shadow_maps,
                &self.sky,
                (&self.ground, &self.cloud_shade),
            );
        }
        self.ground.update(gpu, &frame.ground)?;
        if self.updates_only {
            gpu.queue.submit([]);
            return Ok(());
        }
        gpu.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let panels = panel_instances(&frame.panels, f64::from(self.width), f64::from(self.height));
        let panels = (!panels.is_empty()).then(|| gpu.vertex_buffer(&panels));
        let waiting = self.extras.waiting();
        let notice = (!waiting.is_empty()).then(|| Label {
            text: format!("Ainda preparando: {}", waiting.join(", ")),
            position: (self.width as f32 / 2.0, self.height as f32 * 0.93),
            size: (self.height as f32 / 55.0).max(14.0),
            color: [0.9, 0.93, 1.0, 0.9],
            anchor: Anchor::BottomCenter,
        });
        let sections: Vec<Section> = frame
            .labels
            .iter()
            .chain(&notice)
            .flat_map(sections)
            .collect();
        self.text
            .queue(&gpu.device, &gpu.queue, sections)
            .map_err(|error| format!("Falha ao desenhar textos: {error}"))?;

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        if let Some(times) = &mut self.times {
            times.after(&mut encoder, "início");
        }
        let haze_offset = std::mem::offset_of!(Globals, haze) as u64;
        self.sky
            .prepare(gpu, &mut encoder, &air, &self.globals, haze_offset);
        if let Some(times) = &mut self.times {
            times.after(&mut encoder, "céu");
        }
        let cloud_scene = CloudScene {
            sun: environment.sun_direction,
            uses_real_sun: environment.uses_real_sun,
            sea_level: environment.sea_level,
            sea: environment.sea,
            near: frame.near,
            view: [
                globals.camera_right,
                globals.camera_up,
                globals.camera_forward,
            ],
        };
        if let Some(layer) = self.extras.clouds.get_mut() {
            let (shade, clouds) = (&self.cloud_shade, frame.clouds.as_ref());
            layer.prepare(gpu, &mut encoder, shade, clouds, &cloud_scene);
        }
        if let Some(times) = &mut self.times {
            times.after(&mut encoder, "sombra das nuvens");
        }
        let display = self.upscaling.scene(target);
        let vegetation = self.extras.vegetation.get();
        if let Some(shadows) = self.extras.shadows.get_mut() {
            shadows.render(
                gpu,
                &mut encoder,
                &self.shadow_maps,
                &mut self.grids,
                vegetation,
                bytemuck::bytes_of(&globals),
                environment,
                pose.eye,
                pose.geodetic.up(),
                frame.shadows.as_ref(),
                (pose, f64::from(aspect)),
            );
        }
        if let Some(times) = &mut self.times {
            times.after(&mut encoder, "sombras");
        }
        stats::begin_view();
        let sight = Sight::view(pose, f64::from(aspect), frame.exaggeration);
        let mut nearest_first = frame.tiles.clone();
        nearest_first.sort_by(|(a, _), (b, _)| {
            let gap = |tile: &TileMesh| {
                let (center, radius) = tile.bounding_sphere();
                center.distance(pose.eye) - radius
            };
            gap(a).total_cmp(&gap(b))
        });
        let tiles = self.grids.batch(gpu, pose.eye, &nearest_first);
        if environment.sea > MIN_VISIBLE_AMOUNT {
            self.water.prepare(gpu, &mut encoder, &environment.waves);
        }
        if let Some(times) = &mut self.times {
            times.after(&mut encoder, "ondas");
        }
        let water_view = WaterView {
            eye: pose.geodetic,
            sea_level: environment.sea_level,
            sea: environment.sea,
            near: frame.near,
            tiles: tiles.tiles(),
            waves: &environment.waves,
        };
        self.water.place(gpu, &water_view);
        let reflecting = self.water.reflecting_scene(gpu, &water_view, size);
        let scene = reflecting.as_ref().unwrap_or(display);
        self.hidden
            .begin(gpu, pose.eye, frustum_normals(pose, f64::from(aspect)));
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ground"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(environment.background.x),
                            g: f64::from(environment.background.y),
                            b: f64::from(environment.background.z),
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: self.hidden.queries(),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            self.buildings.draw(
                gpu,
                &mut pass,
                &sight,
                &frame.buildings,
                frame.facades,
                Some(&mut self.hidden),
            );
            if let Some(remarkable) = self.extras.remarkable.get() {
                remarkable.draw(gpu, &mut pass, &sight, &frame.remarkable);
            }
            if let Some(times) = &mut self.times {
                times.after_draws(&mut pass, "prédios");
            }
            if let Some(details) = self.extras.city_details.get() {
                details.draw(
                    gpu,
                    &mut pass,
                    &sight,
                    &frame.city_details,
                    &mut self.hidden,
                );
            }
            if let Some(times) = &mut self.times {
                times.after_draws(&mut pass, "piso e mobiliário");
            }
            if let Some(railways) = self.extras.railways.get() {
                railways.draw(gpu, &mut pass, &sight, &frame.railways);
            }
            let street_detail = StreetDetail::for_reach(frame.facades.reach);
            self.streets.draw(
                gpu,
                &mut pass,
                &sight,
                &frame.streets,
                street_detail,
                &mut self.hidden,
            );
            if let Some(airports) = self.extras.airports.get() {
                airports.draw(gpu, &mut pass, pose.eye, &frame.airports);
            }
            if let Some(times) = &mut self.times {
                times.after_draws(&mut pass, "trilhos, ruas e aeroporto");
            }
            self.water.draw_ground(&mut pass, &tiles);
            if let Some(roads) = self.extras.world_roads.get() {
                roads.draw(gpu, &mut pass, pose.eye, &frame.world_roads);
            }
            self.hidden.ask(gpu, &mut pass);
            drop(pass);
            self.hidden.resolve(&mut encoder);
            if let Some(times) = &mut self.times {
                times.after(&mut encoder, "chão");
            }
            let view = OcclusionView {
                color: &self.color,
                depth: &self.depth,
                size,
                near: frame.near,
                reach: frame.occlusion,
            };
            if let Some(occlusion) = self.extras.occlusion.get_mut() {
                occlusion.apply(gpu, &mut encoder, &self.bind_group, view);
            }
            if let Some(times) = &mut self.times {
                times.after(&mut encoder, "oclusão");
            }
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color,
                    depth_slice: None,
                    resolve_target: Some(scene),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            let trees = TreeView {
                pose,
                aspect,
                render_scale: frame.render_scale,
                exaggeration: frame.exaggeration,
                plants: frame.plants,
            };
            if let Some(vegetation) = self.extras.vegetation.get_mut() {
                vegetation.draw(gpu, &mut pass, &trees, &frame.vegetation);
            }
            if let Some(times) = &mut self.times {
                times.after_draws(&mut pass, "plantas");
            }
            self.bodies.draw_solids(gpu, &mut pass, &frame.bodies);
            if environment.sky > MIN_VISIBLE_AMOUNT {
                self.sky.draw(&mut pass);
            }
            if let Some(stars) = &frame.stars {
                self.stars.draw(gpu, &mut pass, stars);
            }
            self.orbits.draw(gpu, &mut pass, &frame.lines);
            if let Some(times) = &mut self.times {
                times.after_draws(&mut pass, "céu visível");
            }
            if environment.sea > MIN_VISIBLE_AMOUNT {
                self.water.draw(&mut pass, &tiles);
            }
            if let Some(times) = &mut self.times {
                times.after_draws(&mut pass, "água");
            }
            if let Some(details) = self.extras.city_details.get() {
                details.draw_light_pools(gpu, &mut pass, &sight, &frame.city_details);
            }
            if let Some(remarkable) = self.extras.remarkable.get() {
                remarkable.draw_glass(gpu, &mut pass, &sight, &frame.remarkable);
            }
            self.sky.draw_from_above(&mut pass, &air);
            self.bodies.draw_overlays(gpu, &mut pass, &frame.overlays);
        }
        if let Some(times) = &mut self.times {
            times.after(&mut encoder, "vidros e fim da cena");
        }
        let (shade, depth) = (&self.cloud_shade, &self.depth);
        if let Some(clouds) = self.extras.clouds.get_mut() {
            clouds.draw(gpu, &mut encoder, shade, depth, size, scene);
        }
        if let Some(times) = &mut self.times {
            times.after(&mut encoder, "nuvens");
        }
        if let Some(source) = &reflecting {
            let targets = Targets {
                depth,
                source,
                target: display,
            };
            self.water
                .reflect(gpu, &mut encoder, &self.bind_group, &tiles, &targets);
        }
        if let Some(times) = &mut self.times {
            times.after(&mut encoder, "reflexos");
        }
        self.upscaling.draw(&mut encoder, target);
        {
            let mut pass = load_pass(&mut encoder, "text", target);
            if let Some(panels) = &panels {
                pass.set_pipeline(&self.panel_pipeline);
                pass.set_vertex_buffer(0, panels.slice(..));
                pass.draw(0..4, 0..frame.panels.len() as u32);
            }
            self.text.draw(&mut pass);
        }
        if let Some(times) = &mut self.times {
            times.after(&mut encoder, "ampliação e texto");
        }
        if let Some(times) = &mut self.times {
            times.finish(&mut encoder);
        }
        gpu.queue.submit([encoder.finish()]);
        self.hidden.finish();
        pass_times::lap("envio para a placa");
        Ok(())
    }
}

pub fn panel_instances(panels: &[Panel], width: f64, height: f64) -> Vec<[f32; 8]> {
    let x = |value: f64| (value / width * 2.0 - 1.0) as f32;
    let y = |value: f64| (1.0 - value / height * 2.0) as f32;
    panels
        .iter()
        .map(|panel| {
            let [left, top, right, bottom] = panel.area;
            let [red, green, blue, alpha] = panel.color;
            let [red, green, blue] = [red, green, blue].map(|value| value * alpha);
            [
                x(left),
                y(top),
                x(right),
                y(bottom),
                red,
                green,
                blue,
                alpha,
            ]
        })
        .collect()
}

pub fn load_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

fn globals_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    snow: &SnowTexture,
    shadows: &ShadowMaps,
    sky: &SkyLayer,
    (ground, cloud_shade): (&GroundSurface, &CloudShade),
) -> wgpu::BindGroup {
    let [uniform, maps, sampler] = shadows.entries();
    let [sky_view, sky_sampler, transmittance, multiple] = sky.entries();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("globals"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&snow.view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&snow.sampler),
            },
            uniform,
            maps,
            sampler,
            sky_view,
            sky_sampler,
            transmittance,
            multiple,
        ]
        .into_iter()
        .chain(ground.bind_entries())
        .chain(cloud_shade.bind_entries())
        .collect::<Vec<_>>(),
    })
}

pub fn view_projection(pose: &Pose, near: f64, aspect: f32) -> Mat4 {
    let focal = 1.0 / (VERTICAL_FOV as f32 / 2.0).tan();
    let projection = Mat4::from_cols(
        Vec4::new(focal / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, focal, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, -1.0),
        Vec4::new(0.0, 0.0, near as f32, 0.0),
    );
    let view = Mat4::from_cols(
        pose.right.as_vec3().extend(0.0),
        pose.up.as_vec3().extend(0.0),
        (-pose.forward).as_vec3().extend(0.0),
        Vec4::W,
    )
    .transpose();
    projection * view
}

pub fn panel_pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("panel"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shaders/panel.wgsl").into()),
    });
    let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("panel"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vertex_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<[f32; 8]>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attributes,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fragment_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: crate::startup::cache::get(),
    })
}

pub fn load_font() -> Result<FontArc, String> {
    FONT_PATHS
        .iter()
        .find_map(|path| FontArc::try_from_vec(std::fs::read(path).ok()?).ok())
        .ok_or_else(|| "Nenhuma fonte do sistema foi encontrada para os textos".to_owned())
}

pub fn sections(label: &Label) -> [Section<'_>; 2] {
    let (horizontal, vertical) = match label.anchor {
        Anchor::TopLeft => (HorizontalAlign::Left, VerticalAlign::Top),
        Anchor::BottomLeft => (HorizontalAlign::Left, VerticalAlign::Bottom),
        Anchor::BottomRight => (HorizontalAlign::Right, VerticalAlign::Bottom),
        Anchor::BottomCenter => (HorizontalAlign::Center, VerticalAlign::Bottom),
    };
    let shadow = (label.size / 14.0).max(1.0);
    [(shadow, [0.0, 0.0, 0.0, 0.85]), (0.0, label.color)].map(|(shift, color)| {
        Section::default()
            .with_screen_position((
                label.position.0.round() + shift,
                label.position.1.round() + shift,
            ))
            .with_layout(Layout::default().h_align(horizontal).v_align(vertical))
            .add_text(
                Text::new(&label.text)
                    .with_scale(label.size)
                    .with_color(color),
            )
    })
}
