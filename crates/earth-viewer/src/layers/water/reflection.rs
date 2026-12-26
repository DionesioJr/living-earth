use bytemuck::{Pod, Zeroable};

use crate::layers::SAMPLES;
use crate::renderer::Gpu;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
pub struct Frame {
    pub near: f32,
    pub width: f32,
    pub height: f32,
    pub fade: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
pub struct Shore {
    pub east: [f32; 4],
    pub north: [f32; 4],
    pub origin: [f32; 4],
}

pub struct Targets<'a> {
    pub depth: &'a wgpu::TextureView,
    pub source: &'a wgpu::TextureView,
    pub target: &'a wgpu::TextureView,
}

pub struct Reflection {
    finish: wgpu::RenderPipeline,
    pub layout: wgpu::BindGroupLayout,
    frame: wgpu::Buffer,
    shore: wgpu::Buffer,
    scene: Option<((u32, u32), wgpu::TextureView)>,
    format: wgpu::TextureFormat,
}

impl Reflection {
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat, globals: &wgpu::BindGroupLayout) -> Self {
        let device = &gpu.device;
        let uniform = |size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("water reflection"),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let layout = bind_group_layout(device);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("water finish"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../../shaders/globals.wgsl"),
                    include_str!("../../shaders/water_finish.wgsl")
                )
                .into(),
            ),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water finish"),
            bind_group_layouts: &[Some(globals), Some(&layout)],
            immediate_size: 0,
        });
        let finish = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water finish"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fragment_main"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            finish,
            layout,
            frame: uniform(size_of::<Frame>()),
            shore: uniform(size_of::<Shore>()),
            scene: None,
            format,
        }
    }

    pub fn scene(&mut self, gpu: &Gpu, size: (u32, u32)) -> wgpu::TextureView {
        if let Some((current, view)) = &self.scene
            && *current == size
        {
            return view.clone();
        }
        let view = gpu
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("water reflection scene"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        self.scene = Some((size, view.clone()));
        view
    }

    pub fn write(&self, gpu: &Gpu, frame: Frame, shore: Shore) {
        gpu.queue
            .write_buffer(&self.frame, 0, bytemuck::bytes_of(&frame));
        gpu.queue
            .write_buffer(&self.shore, 0, bytemuck::bytes_of(&shore));
    }

    pub fn group(&self, gpu: &Gpu, targets: &Targets) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water reflection"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(targets.source),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(targets.depth),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.frame.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: self.shore.as_entire_binding(),
                },
            ],
        })
    }

    pub fn finish(
        &self,
        pass: &mut wgpu::RenderPass,
        globals: &wgpu::BindGroup,
        group: &wgpu::BindGroup,
    ) {
        pass.set_pipeline(&self.finish);
        pass.set_bind_group(0, globals, &[]);
        pass.set_bind_group(1, group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let uniform = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("water reflection"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: SAMPLES > 1,
                },
            ),
            entry(2, uniform),
            entry(3, uniform),
        ],
    })
}
