use super::tiles::{TileBatch, tile_pipeline};
use super::{PipelineFactory, SurfaceKind};

pub struct TerrainLayer {
    pipeline: wgpu::RenderPipeline,
}

impl TerrainLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let source = concat!(
            include_str!("../shaders/tile.wgsl"),
            include_str!("../shaders/water_surface.wgsl"),
            include_str!("../shaders/ocean_surface.wgsl"),
            include_str!("../shaders/water_color.wgsl"),
            include_str!("../shaders/inland_water.wgsl"),
            include_str!("../shaders/ground.wgsl"),
            include_str!("../shaders/terrain.wgsl")
        );
        Self {
            pipeline: tile_pipeline(factory, source, SurfaceKind::Opaque),
        }
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass, batch: &TileBatch) {
        pass.set_pipeline(&self.pipeline);
        batch.draw_ground(pass);
    }
}
