use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use earth_core::lod::DrawTile;
use earth_core::mesh::{
    GridStride, GroundGrid, GroundVertex, SurfaceTexel, TerrainMesh, VERTEX_COUNT,
};
use earth_core::tile::{TILE_SAMPLES, TileId};
use glam::{DVec3, Mat4, Vec3, Vec4};
use wgpu::util::DeviceExt;
use wgpu_text::glyph_brush::ab_glyph::FontArc;
use wgpu_text::glyph_brush::{HorizontalAlign, Layout, Section, Text, VerticalAlign};
use wgpu_text::{BrushBuilder, TextBrush};

use crate::camera::{Pose, VERTICAL_FOV};

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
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
    padding: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TileInstance {
    offset: Vec3,
    skirt: f32,
    center: Vec3,
    has_relief: f32,
    east: Vec3,
    north: Vec3,
    up: Vec3,
}

pub const KIND_LIT: u32 = 0;
pub const KIND_EMISSIVE: u32 = 1;
pub const KIND_MARKER: u32 = 2;
pub const KIND_GLOW: u32 = 3;
pub const KIND_RING: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct BodyInstance {
    pub center: Vec3,
    pub radius: f32,
    pub color: Vec3,
    pub half_extent: f32,
    pub light_direction: Vec3,
    pub kind: u32,
    pub axis: Vec3,
    pub inner_fraction: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LineVertex {
    pub position: Vec3,
    pub color: [f32; 4],
}

#[derive(Clone, Copy, PartialEq)]
enum SurfaceKind {
    Opaque,
    Cutout,
    Overlay,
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

#[derive(Clone)]
pub struct GroundBuffer {
    vertices: wgpu::Buffer,
    reach: DVec3,
}

pub struct TileMesh {
    surface: wgpu::BindGroup,
    ground: GroundBuffer,
    center: DVec3,
    axes: [Vec3; 3],
    skirt_m: f64,
    has_relief: bool,
    has_ocean: bool,
}

pub struct Environment {
    pub sun_direction: DVec3,
    pub uses_real_sun: bool,
    pub daylight: f64,
    pub sky: f64,
    pub sea: f64,
    pub sea_level: f64,
    pub haze_color: Vec3,
    pub haze_density: f64,
    pub background: Vec3,
}

pub struct Frame<'a> {
    pub pose: Pose,
    pub near: f64,
    pub environment: Environment,
    pub exaggeration: f64,
    pub tiles: Vec<(&'a TileMesh, DrawTile)>,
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
    tile_layout: wgpu::BindGroupLayout,
    tile_sampler: wgpu::Sampler,
}

pub struct Renderer {
    globals: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    sky_pipeline: wgpu::RenderPipeline,
    terrain_pipeline: wgpu::RenderPipeline,
    sea_pipeline: wgpu::RenderPipeline,
    body_pipeline: wgpu::RenderPipeline,
    overlay_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    panel_pipeline: wgpu::RenderPipeline,
    grids: HashMap<GridStride, (wgpu::Buffer, u32)>,
    text: TextBrush<FontArc>,
    format: wgpu::TextureFormat,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    width: u32,
    height: u32,
}

impl TileMesh {
    pub const BYTES: usize =
        TILE_SAMPLES * TILE_SAMPLES * (size_of::<SurfaceTexel>() + size_of::<i16>());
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
            ],
        });
        let tile_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tile"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let gpu = Self {
            tile_layout,
            tile_sampler,
            device,
            queue,
            adapter_name: adapter.get_info().name,
        };
        Ok((gpu, adapter))
    }

    pub fn upload_ground(&self, grid: &GroundGrid) -> GroundBuffer {
        GroundBuffer {
            vertices: self.vertex_buffer(&grid.vertices),
            reach: grid.reach,
        }
    }

    pub fn upload(&self, mesh: &TerrainMesh, ground: GroundBuffer, has_relief: bool) -> TileMesh {
        let [east, north, up] = mesh.axes;
        let reach = ground.reach;
        TileMesh {
            surface: self.surface_texture(&mesh.surface),
            center: mesh.center,
            axes: [east * reach.x, north * reach.y, up * reach.z].map(|axis| axis.as_vec3()),
            ground,
            skirt_m: mesh.skirt_m,
            has_relief,
            has_ocean: mesh.detail.elevations.lowest_m < 0.0,
        }
    }

    fn surface_texture(&self, texels: &[SurfaceTexel]) -> wgpu::BindGroup {
        let side = TILE_SAMPLES as u32;
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("tile surface"),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(texels),
        );
        let view = texture.create_view(&Default::default());
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tile"),
            layout: &self.tile_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.tile_sampler),
                },
            ],
        })
    }

    fn vertex_buffer<T: Pod>(&self, contents: &[T]) -> wgpu::Buffer {
        self.device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(contents),
                usage: wgpu::BufferUsages::VERTEX,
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
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });
        let [space_layout, terrain_layout] = [
            &[Some(&layout)][..],
            &[Some(&layout), Some(&gpu.tile_layout)][..],
        ]
        .map(|layouts| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: layouts,
                immediate_size: 0,
            })
        });

        let terrain_attributes = wgpu::vertex_attr_array![
            0 => Snorm16x4
        ];
        let tile_attributes = wgpu::vertex_attr_array![
            3 => Float32x3, 4 => Float32, 5 => Float32x3, 6 => Float32,
            7 => Float32x3, 8 => Float32x3, 9 => Float32x3
        ];
        let body_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32, 2 => Float32x3, 3 => Float32, 4 => Float32x3, 5 => Uint32,
            6 => Float32x3, 7 => Float32
        ];
        let line_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
        let pipeline = |layout: &wgpu::PipelineLayout,
                        source: &str,
                        buffers: &[Option<wgpu::VertexBufferLayout>],
                        topology: wgpu::PrimitiveTopology,
                        cull_mode: Option<wgpu::Face>,
                        surface: SurfaceKind| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(
                    format!("{}\n{source}", include_str!("shaders/globals.wgsl")).into(),
                ),
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vertex_main"),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    cull_mode,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(surface != SurfaceKind::Overlay),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    alpha_to_coverage_enabled: surface == SurfaceKind::Cutout,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fragment_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: (surface == SurfaceKind::Overlay)
                            .then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let terrain_buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<GroundVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &terrain_attributes,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<TileInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &tile_attributes,
            }),
        ];
        let terrain_pipeline = pipeline(
            &terrain_layout,
            concat!(
                include_str!("shaders/tile.wgsl"),
                include_str!("shaders/terrain.wgsl")
            ),
            &terrain_buffers,
            wgpu::PrimitiveTopology::TriangleList,
            Some(wgpu::Face::Back),
            SurfaceKind::Opaque,
        );
        let sea_pipeline = pipeline(
            &terrain_layout,
            concat!(
                include_str!("shaders/tile.wgsl"),
                include_str!("shaders/sea.wgsl")
            ),
            &terrain_buffers,
            wgpu::PrimitiveTopology::TriangleList,
            Some(wgpu::Face::Back),
            SurfaceKind::Overlay,
        );
        let sky_pipeline = pipeline(
            &space_layout,
            include_str!("shaders/sky.wgsl"),
            &[],
            wgpu::PrimitiveTopology::TriangleList,
            None,
            SurfaceKind::Overlay,
        );
        let [body_pipeline, overlay_pipeline] =
            [SurfaceKind::Cutout, SurfaceKind::Overlay].map(|surface| {
                pipeline(
                    &space_layout,
                    include_str!("shaders/body.wgsl"),
                    &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<BodyInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &body_attributes,
                    })],
                    wgpu::PrimitiveTopology::TriangleStrip,
                    None,
                    surface,
                )
            });
        let line_pipeline = pipeline(
            &space_layout,
            include_str!("shaders/line.wgsl"),
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<LineVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &line_attributes,
            })],
            wgpu::PrimitiveTopology::LineList,
            None,
            SurfaceKind::Overlay,
        );
        let (color, depth) = attachments(device, format, width, height);
        Ok(Self {
            globals,
            bind_group,
            sky_pipeline,
            terrain_pipeline,
            sea_pipeline,
            body_pipeline,
            overlay_pipeline,
            line_pipeline,
            panel_pipeline: panel_pipeline(device, format),
            grids: GridStride::choices(TileId::containing(0, 0.0, 0.0))
                .into_iter()
                .map(|stride| (stride, grid(device, stride)))
                .collect(),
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
            padding: 0.0,
        };
        gpu.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let instances: Vec<TileInstance> = frame
            .tiles
            .iter()
            .map(|(tile, drawn)| TileInstance {
                offset: (tile.center - pose.eye).as_vec3(),
                skirt: tile.skirt_m.max(2.0 * drawn.tolerance_m) as f32,
                center: tile.center.as_vec3(),
                has_relief: f32::from(u8::from(tile.has_relief)),
                east: tile.axes[0],
                north: tile.axes[1],
                up: tile.axes[2],
            })
            .collect();
        let instances = (!instances.is_empty()).then(|| gpu.vertex_buffer(&instances));
        let bodies = (!frame.bodies.is_empty()).then(|| gpu.vertex_buffer(&frame.bodies));
        let overlays = (!frame.overlays.is_empty()).then(|| gpu.vertex_buffer(&frame.overlays));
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
        let lines = (!frame.lines.is_empty()).then(|| gpu.vertex_buffer(&frame.lines));
        let strides = frame
            .tiles
            .iter()
            .flat_map(|(_, drawn)| [drawn.stride, drawn.sea_stride]);
        for stride in strides {
            self.grids
                .entry(stride)
                .or_insert_with(|| grid(&gpu.device, stride));
        }
        let sections: Vec<Section> = frame.labels.iter().flat_map(sections).collect();
        self.text
            .queue(&gpu.device, &gpu.queue, sections)
            .map_err(|error| format!("Falha ao desenhar textos: {error}"))?;

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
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
            if environment.sky > MIN_VISIBLE_AMOUNT {
                pass.set_pipeline(&self.sky_pipeline);
                pass.draw(0..3, 0..1);
            }
            if let Some(instances) = &instances {
                pass.set_pipeline(&self.terrain_pipeline);
                pass.set_vertex_buffer(1, instances.slice(..));
                for (index, (tile, drawn)) in (0_u32..).zip(&frame.tiles) {
                    let (grid, count) = &self.grids[&drawn.stride];
                    pass.set_index_buffer(grid.slice(..), wgpu::IndexFormat::Uint32);
                    pass.set_bind_group(1, &tile.surface, &[]);
                    pass.set_vertex_buffer(0, tile.ground.vertices.slice(..));
                    pass.draw_indexed(0..*count, 0, index..index + 1);
                }
            }
            if let Some(bodies) = &bodies {
                pass.set_pipeline(&self.body_pipeline);
                pass.set_vertex_buffer(0, bodies.slice(..));
                pass.draw(0..4, 0..frame.bodies.len() as u32);
            }
            if let Some(lines) = &lines {
                pass.set_pipeline(&self.line_pipeline);
                pass.set_vertex_buffer(0, lines.slice(..));
                pass.draw(0..frame.lines.len() as u32, 0..1);
            }
            if let Some(instances) = &instances
                && environment.sea > MIN_VISIBLE_AMOUNT
            {
                pass.set_pipeline(&self.sea_pipeline);
                pass.set_vertex_buffer(1, instances.slice(..));
                for (index, (tile, drawn)) in (0_u32..).zip(&frame.tiles) {
                    if tile.has_ocean {
                        let count = TerrainMesh::surface_index_count(drawn.sea_stride) as u32;
                        let (grid, _) = &self.grids[&drawn.sea_stride];
                        pass.set_index_buffer(grid.slice(..), wgpu::IndexFormat::Uint32);
                        pass.set_bind_group(1, &tile.surface, &[]);
                        pass.set_vertex_buffer(0, tile.ground.vertices.slice(..));
                        pass.draw_indexed(0..count, 0, index..index + 1);
                    }
                }
            }
            if let Some(overlays) = &overlays {
                pass.set_pipeline(&self.overlay_pipeline);
                pass.set_vertex_buffer(0, overlays.slice(..));
                pass.draw(0..4, 0..frame.overlays.len() as u32);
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

fn grid(device: &wgpu::Device, stride: GridStride) -> (wgpu::Buffer, u32) {
    let indices = TerrainMesh::indices(stride);
    debug_assert!(indices.iter().all(|index| (*index as usize) < VERTEX_COUNT));
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("grid"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    (buffer, indices.len() as u32)
}

fn attachments(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
) -> (wgpu::TextureView, wgpu::TextureView) {
    let create = |format| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: SAMPLES,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default())
    };
    (create(format), create(DEPTH_FORMAT))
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
            .with_screen_position((label.position.0 + shift, label.position.1 + shift))
            .with_layout(Layout::default().h_align(horizontal).v_align(vertical))
            .add_text(
                Text::new(&label.text)
                    .with_scale(label.size)
                    .with_color(color),
            )
    })
}
