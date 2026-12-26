use crate::renderer::Gpu;

const HALF_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Float;
const FADE_END_M: f64 = 2_500.0;
const REACH_FOR_TWO_SLICES: f64 = 0.75;
const STEPS: f32 = 3.0;

pub struct OcclusionView<'a> {
    pub color: &'a wgpu::TextureView,
    pub depth: &'a wgpu::TextureView,
    pub size: (u32, u32),
    pub near: f64,
    pub reach: Option<f64>,
}

struct Targets {
    size: (u32, u32),
    raw: wgpu::TextureView,
    blurred: wgpu::TextureView,
}

pub struct AmbientOcclusionLayer {
    layout: wgpu::BindGroupLayout,
    settings: wgpu::Buffer,
    occlusion: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    targets: Option<Targets>,
}

impl AmbientOcclusionLayer {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        globals: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let layout = bind_group_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ambient occlusion"),
            bind_group_layouts: &[Some(globals), Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ambient occlusion"),
            source: wgpu::ShaderSource::Wgsl(
                format!(
                    "{}\n{}",
                    include_str!("../shaders/globals.wgsl"),
                    include_str!("../shaders/ambient_occlusion.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = |entry, target: wgpu::ColorTargetState, count| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vertex_main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(target)],
                }),
                multiview_mask: None,
                cache: crate::startup::cache::get(),
            })
        };
        let multiply = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::Src,
            operation: wgpu::BlendOperation::Add,
        };
        Self {
            occlusion: pipeline("occlusion_main", HALF_FORMAT.into(), 1),
            blur: pipeline("blur_main", HALF_FORMAT.into(), 1),
            composite: pipeline(
                "composite_main",
                wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: multiply,
                        alpha: wgpu::BlendComponent::REPLACE,
                    }),
                    write_mask: wgpu::ColorWrites::COLOR,
                },
                samples,
            ),
            settings: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ambient occlusion"),
                size: size_of::<[f32; 4]>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            layout,
            targets: None,
        }
    }

    pub fn apply(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        globals: &wgpu::BindGroup,
        view: OcclusionView,
    ) {
        let Some(reach) = view.reach else {
            return;
        };
        let fade_end = FADE_END_M * reach;
        if view.near >= fade_end {
            return;
        }
        let slices = if reach < REACH_FOR_TWO_SLICES {
            1.0
        } else {
            2.0
        };
        let settings = [slices, STEPS, fade_end as f32, 0.0];
        gpu.queue
            .write_buffer(&self.settings, 0, bytemuck::cast_slice(&settings));
        if self
            .targets
            .as_ref()
            .is_none_or(|targets| targets.size != view.size)
        {
            self.targets = Some(Targets::new(&gpu.device, view.size));
        }
        let Some(targets) = &self.targets else {
            return;
        };
        let group = |source| self.bind_group(&gpu.device, view.depth, source);
        let (from_raw, from_blurred) = (group(&targets.raw), group(&targets.blurred));
        let passes = [
            (&self.occlusion, &from_blurred, &targets.raw),
            (&self.blur, &from_raw, &targets.blurred),
            (&self.composite, &from_blurred, view.color),
        ];
        for (pipeline, group, target) in passes {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ambient occlusion"),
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
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, globals, &[]);
            pass.set_bind_group(1, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn bind_group(
        &self,
        device: &wgpu::Device,
        depth: &wgpu::TextureView,
        source: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ambient occlusion"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(source),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.settings.as_entire_binding(),
                },
            ],
        })
    }
}

impl Targets {
    fn new(device: &wgpu::Device, size: (u32, u32)) -> Self {
        let create = || {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("ambient occlusion"),
                    size: wgpu::Extent3d {
                        width: size.0.div_ceil(2),
                        height: size.1.div_ceil(2),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    texture_binding_view_dimension: None,
                    format: HALF_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        Self {
            size,
            raw: create(),
            blurred: create(),
        }
    }
}

fn bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ambient occlusion"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: true,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                2,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
        ],
    })
}
