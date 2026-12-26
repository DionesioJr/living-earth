mod air;
mod light;
mod luts;
mod table;

pub use air::{Air, AirInput, AirUniform, air, space_share};
pub use light::{Eye, Light, LightUniform, horizon_radiance};
pub use luts::SkyLuts;

use super::{PipelineFactory, PipelineSpec, SurfaceKind};
use crate::renderer::Gpu;

pub const CREDIT: &str = "Céu e névoa: modelo de Hillaire (2020), adaptado de webgpu-sky-atmosphere (MIT, Lukas Herzberger e Epic Games)";

pub struct SkyLayer {
    background: wgpu::RenderPipeline,
    from_above: wgpu::RenderPipeline,
    luts: SkyLuts,
}

impl SkyLayer {
    pub fn new(factory: &PipelineFactory, luts: SkyLuts) -> Self {
        let build = |surface| {
            factory.build(PipelineSpec {
                source: include_str!("../shaders/sky.wgsl"),
                uses_tiles: false,
                buffers: &[],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                surface,
            })
        };
        Self {
            background: build(SurfaceKind::Opaque),
            from_above: build(SurfaceKind::Overlay),
            luts,
        }
    }

    pub fn entries(&self) -> [wgpu::BindGroupEntry<'_>; 4] {
        self.luts.entries()
    }

    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        air: &Air,
        globals: &wgpu::Buffer,
        haze_offset: u64,
    ) {
        if let Some(params) = air.luts {
            self.luts.update(gpu, encoder, params, globals, haze_offset);
        }
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.background);
        pass.draw(0..3, 0..1);
    }

    pub fn draw_from_above(&self, pass: &mut wgpu::RenderPass, air: &Air) {
        if air.luts.is_some() {
            pass.set_pipeline(&self.from_above);
            pass.draw(0..3, 1..2);
        }
    }
}
