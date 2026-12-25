use bytemuck::{Pod, Zeroable};
use earth_core::lod::DrawTile;
use earth_core::waves::WAVE_COUNT;
use glam::{DVec3, Mat4, Vec3, Vec4};
use wgpu::util::DeviceExt;
use wgpu_text::glyph_brush::ab_glyph::FontArc;
use wgpu_text::glyph_brush::{HorizontalAlign, Layout, Section, Text, VerticalAlign};
use wgpu_text::{BrushBuilder, TextBrush};

use crate::camera::{Pose, VERTICAL_FOV};
use crate::layers::airports::{AirportLayer, AirportPavement};
use crate::layers::bodies::{BodyInstance, BodyLayer};
use crate::layers::buildings::{BuildingBlock, BuildingLayer};
use crate::layers::clouds::{CloudFrame, CloudLayer};
use crate::layers::orbits::{LineVertex, OrbitLayer};
use crate::layers::sky::SkyLayer;
use crate::layers::snow::{SnowFrame, SnowTexture};
use crate::layers::stars::{StarFrame, StarLayer};
use crate::layers::streets::{StreetLayer, StreetRibbons};
use crate::layers::terrain::TerrainLayer;
use crate::layers::tiles::{TileGrids, TileMesh};
use crate::layers::vegetation::{TreeCluster, VegetationLayer};
use crate::layers::water::{WaterLayer, Waves};
use crate::layers::{PipelineFactory, attachments};

const MIN_VISIBLE_AMOUNT: f64 = 0.004;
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
}

pub struct Frame<'a> {
    pub pose: Pose,
    pub near: f64,
    pub environment: Environment,
    pub stars: Option<StarFrame<'a>>,
    pub clouds: Option<CloudFrame<'a>>,
    pub snow: Option<SnowFrame<'a>>,
    pub exaggeration: f64,
    pub tiles: Vec<(&'a TileMesh, DrawTile)>,
    pub airports: Vec<&'a AirportPavement>,
    pub streets: Vec<&'a StreetRibbons>,
    pub buildings: Vec<&'a BuildingBlock>,
    pub vegetation: Vec<&'a TreeCluster>,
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
    globals: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    snow: SnowTexture,
    sky: SkyLayer,
    stars: StarLayer,
    clouds: CloudLayer,
    terrain: TerrainLayer,
    water: WaterLayer,
    airports: AirportLayer,
    streets: StreetLayer,
    buildings: BuildingLayer,
    vegetation: VegetationLayer,
    bodies: BodyLayer,
    orbits: OrbitLayer,
    panel_pipeline: wgpu::RenderPipeline,
    grids: TileGrids,
    text: TextBrush<FontArc>,
    format: wgpu::TextureFormat,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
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
        let device = &gpu.device;
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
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
            ],
        });
        let snow = SnowTexture::empty(gpu);
        let bind_group = globals_group(device, &layout, &globals, &snow);
        let factory = PipelineFactory::new(device, format, &layout, &gpu.tile_layout);
        let (color, depth) = attachments(device, format, width, height);
        Ok(Self {
            globals,
            layout,
            bind_group,
            snow,
            sky: SkyLayer::new(&factory),
            stars: StarLayer::new(&factory),
            clouds: CloudLayer::new(&factory),
            terrain: TerrainLayer::new(&factory),
            water: WaterLayer::new(&factory),
            airports: AirportLayer::new(&factory),
            streets: StreetLayer::new(&factory),
            buildings: BuildingLayer::new(&factory),
            vegetation: VegetationLayer::new(&factory),
            bodies: BodyLayer::new(&factory),
            orbits: OrbitLayer::new(&factory),
            panel_pipeline: panel_pipeline(device, format),
            grids: TileGrids::new(device),
            text: BrushBuilder::using_font(load_font()?).build(device, width, height, format),
            format,
            color,
            depth,
            width,
            height,
        })
    }

    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        (self.color, self.depth) = attachments(&gpu.device, self.format, width, height);
        self.text
            .resize_view(width as f32, height as f32, &gpu.queue);
        (self.width, self.height) = (width, height);
    }

    pub fn size(&self) -> (f64, f64) {
        (f64::from(self.width), f64::from(self.height))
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
        let aspect = self.width as f32 / self.height as f32;
        let environment = &frame.environment;
        let pose = &frame.pose;
        let tan_half_height = (VERTICAL_FOV / 2.0).tan() as f32;
        let relief_light = pose.up * 0.75 - pose.right * 0.75 - pose.forward * 0.55;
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
            haze: environment
                .haze_color
                .extend(environment.haze_density as f32),
            exaggeration: frame.exaggeration as f32,
            pixels_per_radian: self.pixels_per_radian() as f32,
            sea_level: environment.sea_level as f32,
            wave_amplitude: environment.waves.amplitude_m,
            moon: environment.moon,
            waves: environment.waves.vectors,
            snow: frame.snow.as_ref().map_or(Vec4::ZERO, SnowFrame::amounts),
        };
        if let Some(snow) = &frame.snow
            && self.snow.load(gpu, snow)
        {
            self.bind_group = globals_group(&gpu.device, &self.layout, &self.globals, &self.snow);
        }
        gpu.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let tiles = self.grids.batch(gpu, pose.eye, &frame.tiles);
        let panels: Vec<[f32; 8]> = frame
            .panels
            .iter()
            .map(|panel| {
                let x = |value: f64| (value / f64::from(self.width) * 2.0 - 1.0) as f32;
                let y = |value: f64| (1.0 - value / f64::from(self.height) * 2.0) as f32;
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
            .collect();
        let panels = (!panels.is_empty()).then(|| gpu.vertex_buffer(&panels));
        let sections: Vec<Section> = frame.labels.iter().flat_map(sections).collect();
        self.text
            .queue(&gpu.device, &gpu.queue, sections)
            .map_err(|error| format!("Falha ao desenhar textos: {error}"))?;

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        if let Some(clouds) = &frame.clouds {
            let size = (self.width, self.height);
            self.clouds
                .prepare(gpu, &mut encoder, &self.bind_group, size, clouds);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color,
                    depth_slice: None,
                    resolve_target: Some(target),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(environment.background.x),
                            g: f64::from(environment.background.y),
                            b: f64::from(environment.background.z),
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            self.terrain.draw(&mut pass, &tiles);
            self.airports
                .draw(gpu, &mut pass, pose.eye, &frame.airports);
            self.streets.draw(gpu, &mut pass, pose.eye, &frame.streets);
            self.buildings
                .draw(gpu, &mut pass, pose.eye, &frame.buildings);
            self.vegetation
                .draw(gpu, &mut pass, pose.eye, &frame.vegetation);
            self.bodies.draw_solids(gpu, &mut pass, &frame.bodies);
            if environment.sky > MIN_VISIBLE_AMOUNT {
                self.sky.draw(&mut pass);
            }
            if let Some(stars) = &frame.stars {
                self.stars.draw(gpu, &mut pass, stars);
            }
            self.orbits.draw(gpu, &mut pass, &frame.lines);
            if environment.sea > MIN_VISIBLE_AMOUNT {
                self.water.draw(&mut pass, &tiles);
            }
            self.bodies.draw_overlays(gpu, &mut pass, &frame.overlays);
            if frame.clouds.is_some() {
                self.clouds.draw_from_below(&mut pass);
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("text"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if frame.clouds.is_some() {
                self.clouds.draw_from_above(&mut pass, &self.bind_group);
            }
            if let Some(panels) = &panels {
                pass.set_pipeline(&self.panel_pipeline);
                pass.set_vertex_buffer(0, panels.slice(..));
                pass.draw(0..4, 0..frame.panels.len() as u32);
            }
            self.text.draw(&mut pass);
        }
        gpu.queue.submit([encoder.finish()]);
        Ok(())
    }
}

fn globals_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    snow: &SnowTexture,
) -> wgpu::BindGroup {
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
        ],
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

fn panel_pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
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
        cache: None,
    })
}

fn load_font() -> Result<FontArc, String> {
    FONT_PATHS
        .iter()
        .find_map(|path| FontArc::try_from_vec(std::fs::read(path).ok()?).ok())
        .ok_or_else(|| "Nenhuma fonte do sistema foi encontrada para os textos".to_owned())
}

fn sections(label: &Label) -> [Section<'_>; 2] {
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
