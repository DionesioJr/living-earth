use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use super::{PipelineFactory, PipelineSpec, SurfaceKind, vertex_layout};
use crate::renderer::Gpu;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LineVertex {
    pub position: Vec3,
    pub color: [f32; 4],
}

pub struct OrbitLayer {
    pipeline: wgpu::RenderPipeline,
}

impl OrbitLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
        Self {
            pipeline: factory.build(PipelineSpec {
                source: include_str!("../shaders/line.wgsl"),
                uses_tiles: false,
                buffers: &[Some(vertex_layout::<LineVertex>(&attributes))],
                topology: wgpu::PrimitiveTopology::LineList,
                cull_mode: None,
                surface: SurfaceKind::Overlay,
            }),
        }
    }

    pub fn draw(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass, lines: &[LineVertex]) {
        if lines.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, gpu.vertex_buffer(lines).slice(..));
        pass.draw(0..lines.len() as u32, 0..1);
    }
}
