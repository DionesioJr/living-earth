pub const CREDIT: &str = "AMD FidelityFX Super Resolution 1 (MIT)";

struct Targets {
    scene: wgpu::TextureView,
    easu_source: wgpu::BindGroup,
    enlarged: wgpu::TextureView,
    rcas_source: wgpu::BindGroup,
}

pub struct Upscaling {
    easu: wgpu::RenderPipeline,
    rcas: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    format: wgpu::TextureFormat,
    size: (u32, u32),
    targets: Option<Targets>,
}

impl Upscaling {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32)) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("upscaling"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/upscaling.wgsl").into()),
        });
        Self {
            easu: pipeline(device, &module, "easu_main", format.remove_srgb_suffix()),
            rcas: pipeline(device, &module, "rcas_main", format),
            sampler: device.create_sampler(&Default::default()),
            format,
            size,
            targets: None,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn reset(&mut self, display: (u32, u32)) {
        self.size = display;
        self.targets = None;
    }

    pub fn fit(&mut self, device: &wgpu::Device, display: (u32, u32), scale: f64) -> bool {
        let scaled = |side: u32| ((f64::from(side) * scale).round() as u32).clamp(1, side);
        let size = (scaled(display.0), scaled(display.1));
        if size == self.size {
            return false;
        }
        self.size = size;
        self.targets = (size != display).then(|| self.targets_for(device, display));
        true
    }

    pub fn scene<'a>(&'a self, target: &'a wgpu::TextureView) -> &'a wgpu::TextureView {
        self.targets
            .as_ref()
            .map_or(target, |targets| &targets.scene)
    }

    pub fn draw(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        if let Some(targets) = &self.targets {
            fill(encoder, &targets.enlarged, &self.easu, &targets.easu_source);
            fill(encoder, target, &self.rcas, &targets.rcas_source);
        }
    }

    fn targets_for(&self, device: &wgpu::Device, display: (u32, u32)) -> Targets {
        let perceptual = self.format.remove_srgb_suffix();
        let texture = |(width, height): (u32, u32), format, view_formats: &[_]| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("upscaling"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats,
            })
        };
        let scene = texture(self.size, self.format, &[perceptual]);
        let enlarged = texture(display, perceptual, &[]).create_view(&Default::default());
        let encoded = scene.create_view(&wgpu::TextureViewDescriptor {
            format: Some(perceptual),
            ..Default::default()
        });
        let easu_source = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("upscaling"),
            layout: &self.easu.get_bind_group_layout(0),
            entries: &[
                texture_entry(&encoded),
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let rcas_source = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("upscaling"),
            layout: &self.rcas.get_bind_group_layout(0),
            entries: &[texture_entry(&enlarged)],
        });
        Targets {
            scene: scene.create_view(&Default::default()),
            easu_source,
            enlarged,
            rcas_source,
        }
    }
}

fn texture_entry(view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding: 0,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    fragment: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("upscaling"),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vertex_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: crate::startup::cache::get(),
    })
}

fn fill(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    source: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("upscaling"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, source, &[]);
    pass.draw(0..3, 0..1);
}
