use super::super::tiles::tile_buffers;
use super::super::{DEPTH_FORMAT, SAMPLES, instance_layout, shadows, vertex_layout};
use super::SOURCE;
use crate::startup::cache;

#[derive(Clone)]
pub struct SeaLayouts {
    pub tiles: wgpu::BindGroupLayout,
    pub ocean: wgpu::BindGroupLayout,
    pub reflection: wgpu::BindGroupLayout,
}

#[derive(Clone)]
pub struct CompleteSea {
    pub near: wgpu::RenderPipeline,
    pub reflect_far: wgpu::RenderPipeline,
    pub reflect_near: wgpu::RenderPipeline,
}

impl CompleteSea {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        globals: &wgpu::BindGroupLayout,
        shared: &SeaLayouts,
    ) -> Self {
        let layouts = [Some(globals), Some(&shared.tiles), Some(&shared.ocean)];
        let pipeline_layout = |layouts: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("complete sea"),
                bind_group_layouts: layouts,
                immediate_size: 0,
            })
        };
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("near water"),
            source: wgpu::ShaderSource::Wgsl(
                [
                    include_str!("../../shaders/globals.wgsl"),
                    include_str!("../../shaders/atmosphere.wgsl"),
                    include_str!("../../shaders/sky_view.wgsl"),
                    shadows::RECEIVE,
                    SOURCE,
                ]
                .join("\n")
                .into(),
            ),
        });
        let reflecting =
            pipeline_layout(&[layouts[0], layouts[1], layouts[2], Some(&shared.reflection)]);
        let near_layout = pipeline_layout(&layouts);
        let ring = wgpu::vertex_attr_array![0 => Float32x2];
        let placed = wgpu::vertex_attr_array![1 => Float32x4];
        let ring_buffers = [
            Some(vertex_layout::<[f32; 2]>(&ring)),
            Some(instance_layout::<[f32; 4]>(&placed)),
        ];
        let surface = |entry: &str, layout, buffers: &[_], is_reflection: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                        format,
                        blend: (!is_reflection)
                            .then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: cache::get(),
            })
        };
        Self {
            near: surface("near_main", &near_layout, &ring_buffers, false),
            reflect_far: surface("vertex_main", &reflecting, &tile_buffers(), true),
            reflect_near: surface("near_main", &reflecting, &ring_buffers, true),
        }
    }
}
