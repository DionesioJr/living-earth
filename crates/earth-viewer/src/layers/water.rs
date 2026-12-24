use super::tiles::{TileBatch, tile_pipeline};
use super::{PipelineFactory, SurfaceKind};

pub struct WaterLayer {
    pipeline: wgpu::RenderPipeline,
}

impl WaterLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let source = concat!(
            include_str!("../shaders/tile.wgsl"),
            include_str!("../shaders/sea.wgsl")
        );
        Self {
            pipeline: tile_pipeline(factory, source, SurfaceKind::Overlay),
        }
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass, batch: &TileBatch) {
        pass.set_pipeline(&self.pipeline);
        batch.draw_ocean(pass);
    }
}
