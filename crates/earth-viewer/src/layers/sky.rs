use super::{PipelineFactory, PipelineSpec, SurfaceKind};

pub struct SkyLayer {
    pipeline: wgpu::RenderPipeline,
}

impl SkyLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        Self {
            pipeline: factory.build(PipelineSpec {
                source: include_str!("../shaders/sky.wgsl"),
                uses_tiles: false,
                buffers: &[],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                surface: SurfaceKind::Overlay,
            }),
        }
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.pipeline);
        pass.draw(0..3, 0..1);
    }
}
