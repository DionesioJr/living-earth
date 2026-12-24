use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout};
use crate::renderer::Gpu;

pub const KIND_LIT: u32 = 0;
pub const KIND_EMISSIVE: u32 = 1;
pub const KIND_MARKER: u32 = 2;
pub const KIND_GLOW: u32 = 3;
pub const KIND_RING: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct BodyInstance {
    pub center: Vec3,
    pub radius: f32,
    pub color: Vec3,
    pub half_extent: f32,
    pub light_direction: Vec3,
    pub kind: u32,
    pub axis: Vec3,
    pub inner_fraction: f32,
}

pub struct BodyLayer {
    solid_pipeline: wgpu::RenderPipeline,
    overlay_pipeline: wgpu::RenderPipeline,
}

impl BodyLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32, 2 => Float32x3, 3 => Float32, 4 => Float32x3, 5 => Uint32,
            6 => Float32x3, 7 => Float32
        ];
        let [solid_pipeline, overlay_pipeline] =
            [SurfaceKind::Cutout, SurfaceKind::Overlay].map(|surface| {
                factory.build(PipelineSpec {
                    source: include_str!("../shaders/body.wgsl"),
                    uses_tiles: false,
                    buffers: &[Some(instance_layout::<BodyInstance>(&attributes))],
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    cull_mode: None,
                    surface,
                })
            });
        Self {
            solid_pipeline,
            overlay_pipeline,
        }
    }

    pub fn draw_solids(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass, bodies: &[BodyInstance]) {
        draw(gpu, pass, &self.solid_pipeline, bodies);
    }

    pub fn draw_overlays(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass, bodies: &[BodyInstance]) {
        draw(gpu, pass, &self.overlay_pipeline, bodies);
    }
}

fn draw(
    gpu: &Gpu,
    pass: &mut wgpu::RenderPass,
    pipeline: &wgpu::RenderPipeline,
    bodies: &[BodyInstance],
) {
    if bodies.is_empty() {
        return;
    }
    pass.set_pipeline(pipeline);
    pass.set_vertex_buffer(0, gpu.vertex_buffer(bodies).slice(..));
    pass.draw(0..4, 0..bodies.len() as u32);
}
