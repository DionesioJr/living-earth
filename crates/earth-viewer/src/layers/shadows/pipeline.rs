use crate::layers::{PipelineSpec, SurfaceKind};

pub const RECEIVE: &str = concat!(
    include_str!("../../shaders/shadow_receive.wgsl"),
    include_str!("../../shaders/clouds_shadow.wgsl")
);
const LEAVES: &str = include_str!("../../shaders/shadow_leaves.wgsl");
const SLOPE_BIAS: f32 = -1.5;

pub fn caster_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    spec: PipelineSpec,
) -> wgpu::RenderPipeline {
    let cuts_leaves = spec.surface == SurfaceKind::Cutout;
    let globals = concat!(
        include_str!("../../shaders/globals.wgsl"),
        include_str!("../../shaders/atmosphere.wgsl"),
        include_str!("../../shaders/sky_view.wgsl")
    );
    let leaves = if cuts_leaves { LEAVES } else { "" };
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shadow"),
        source: wgpu::ShaderSource::Wgsl([globals, RECEIVE, spec.source, leaves].join("\n").into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("shadow"),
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
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: wgpu::DepthBiasState {
                constant: 0,
                slope_scale: SLOPE_BIAS,
                clamp: 0.0,
            },
        }),
        multisample: Default::default(),
        fragment: cuts_leaves.then(|| wgpu::FragmentState {
            module: &module,
            entry_point: Some("fragment_shadow"),
            compilation_options: Default::default(),
            targets: &[],
        }),
        multiview_mask: None,
        cache: crate::startup::cache::get(),
    })
}
