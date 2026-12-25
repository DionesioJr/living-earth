pub mod airports;
pub mod bodies;
pub mod buildings;
pub mod clouds;
pub mod orbits;
pub mod sky;
pub mod snow;
pub mod stars;
pub mod streets;
pub mod terrain;
pub mod tiles;
pub mod vegetation;
pub mod water;
pub mod weather;

use bytemuck::Pod;

const SAMPLES: u32 = 4;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[derive(Clone, Copy, PartialEq)]
pub enum SurfaceKind {
    Opaque,
    Cutout,
    Overlay,
}

pub struct PipelineSpec<'a> {
    pub source: &'a str,
    pub uses_tiles: bool,
    pub buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    pub topology: wgpu::PrimitiveTopology,
    pub cull_mode: Option<wgpu::Face>,
    pub surface: SurfaceKind,
}

pub struct PipelineFactory<'a> {
    device: &'a wgpu::Device,
    format: wgpu::TextureFormat,
    space_layout: wgpu::PipelineLayout,
    tile_layout: wgpu::PipelineLayout,
}

impl<'a> PipelineFactory<'a> {
    pub fn new(
        device: &'a wgpu::Device,
        format: wgpu::TextureFormat,
        globals: &wgpu::BindGroupLayout,
        tile: &wgpu::BindGroupLayout,
    ) -> Self {
        let [space_layout, tile_layout] = [&[Some(globals)][..], &[Some(globals), Some(tile)][..]]
            .map(|layouts| {
                device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: None,
                    bind_group_layouts: layouts,
                    immediate_size: 0,
                })
            });
        Self {
            device,
            format,
            space_layout,
            tile_layout,
        }
    }

    pub fn build(&self, spec: PipelineSpec) -> wgpu::RenderPipeline {
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(
                    format!("{}\n{}", include_str!("shaders/globals.wgsl"), spec.source).into(),
                ),
            });
        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(if spec.uses_tiles {
                    &self.tile_layout
                } else {
                    &self.space_layout
                }),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vertex_main"),
                    compilation_options: Default::default(),
                    buffers: spec.buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: spec.topology,
                    cull_mode: spec.cull_mode,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(spec.surface != SurfaceKind::Overlay),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    alpha_to_coverage_enabled: spec.surface == SurfaceKind::Cutout,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fragment_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: self.format,
                        blend: (spec.surface == SurfaceKind::Overlay)
                            .then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
    }
}

pub fn instance_layout<T: Pod>(
    attributes: &[wgpu::VertexAttribute],
) -> wgpu::VertexBufferLayout<'_> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<T>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes,
    }
}

pub fn vertex_layout<T: Pod>(attributes: &[wgpu::VertexAttribute]) -> wgpu::VertexBufferLayout<'_> {
    wgpu::VertexBufferLayout {
        step_mode: wgpu::VertexStepMode::Vertex,
        ..instance_layout::<T>(attributes)
    }
}

pub fn attachments(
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
