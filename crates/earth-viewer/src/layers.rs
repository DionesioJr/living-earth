pub mod airports;
pub mod ambient_occlusion;
pub mod bodies;
pub mod buildings;
pub mod city_details;
pub mod clouds;
pub mod facade_materials;
pub mod facade_quality;
pub mod facades;
pub mod ground_plants;
pub mod lamps;
pub mod near_facades;
pub mod orbits;
pub mod railways;
pub mod remarkable;
pub mod shadows;
pub mod sky;
pub mod snow;
pub mod stars;
pub mod streets;
pub mod terrain;
pub mod tiles;
pub mod upscaling;
pub mod vegetation;
pub mod water;
pub mod weather;
pub mod world_roads;

use bytemuck::Pod;

pub const SAMPLES: u32 = 4;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

pub const GLOW_BLENDING: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Dst,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

#[derive(Clone, Copy, PartialEq)]
pub enum SurfaceKind {
    Opaque,
    Cutout,
    Overlay,
    Glow,
    DepthOnly,
    Exact,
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
    globals_layout: wgpu::BindGroupLayout,
    space_layout: wgpu::PipelineLayout,
    tile_layout: wgpu::PipelineLayout,
    globals_size: u64,
    casts: bool,
}

impl<'a> PipelineFactory<'a> {
    pub fn new(
        device: &'a wgpu::Device,
        format: wgpu::TextureFormat,
        globals: &wgpu::BindGroupLayout,
        tile: &wgpu::BindGroupLayout,
        globals_size: u64,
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
            globals_layout: globals.clone(),
            space_layout,
            tile_layout,
            globals_size,
            casts: false,
        }
    }

    fn casting(&self) -> Self {
        Self {
            globals_layout: self.globals_layout.clone(),
            space_layout: self.space_layout.clone(),
            tile_layout: self.tile_layout.clone(),
            casts: true,
            ..*self
        }
    }

    pub fn build(&self, spec: PipelineSpec) -> wgpu::RenderPipeline {
        let layout = if spec.uses_tiles {
            &self.tile_layout
        } else {
            &self.space_layout
        };
        self.build_in(spec, layout)
    }

    pub fn build_with(
        &self,
        spec: PipelineSpec,
        extra: &wgpu::BindGroupLayout,
    ) -> wgpu::RenderPipeline {
        let layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&self.globals_layout), Some(extra)],
                immediate_size: 0,
            });
        self.build_in(spec, &layout)
    }

    fn build_in(&self, spec: PipelineSpec, layout: &wgpu::PipelineLayout) -> wgpu::RenderPipeline {
        if self.casts {
            return shadows::caster_pipeline(self.device, layout, spec);
        }
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(
                    [
                        include_str!("shaders/globals.wgsl"),
                        include_str!("shaders/atmosphere.wgsl"),
                        include_str!("shaders/sky_view.wgsl"),
                        shadows::RECEIVE,
                        spec.source,
                    ]
                    .join("\n")
                    .into(),
                ),
            });
        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(layout),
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
                    depth_write_enabled: Some(!matches!(
                        spec.surface,
                        SurfaceKind::Overlay | SurfaceKind::Glow | SurfaceKind::Exact
                    )),
                    depth_compare: Some(if spec.surface == SurfaceKind::Exact {
                        wgpu::CompareFunction::Equal
                    } else {
                        wgpu::CompareFunction::Greater
                    }),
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
                    entry_point: Some(if spec.surface == SurfaceKind::DepthOnly {
                        "depth_main"
                    } else {
                        "fragment_main"
                    }),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: self.format,
                        blend: match spec.surface {
                            SurfaceKind::Overlay => {
                                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)
                            }
                            SurfaceKind::Glow => Some(GLOW_BLENDING),
                            _ => None,
                        },
                        write_mask: if spec.surface == SurfaceKind::DepthOnly {
                            wgpu::ColorWrites::empty()
                        } else {
                            wgpu::ColorWrites::ALL
                        },
                    })],
                }),
                multiview_mask: None,
                cache: crate::startup::cache::get(),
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
    let create = |format, usage| {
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
                usage,
                view_formats: &[],
            })
            .create_view(&Default::default())
    };
    let target = wgpu::TextureUsages::RENDER_ATTACHMENT;
    (
        create(format, target),
        create(DEPTH_FORMAT, target | wgpu::TextureUsages::TEXTURE_BINDING),
    )
}
