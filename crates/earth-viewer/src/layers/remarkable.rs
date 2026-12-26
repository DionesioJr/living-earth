use bytemuck::{Pod, Zeroable};
use earth_core::remarkable::{RemarkableMesh, RemarkableVertex};
use glam::{DVec3, Vec3};

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    offset: Vec3,
    east: Vec3,
    north: Vec3,
    up: Vec3,
}

pub struct RemarkableBlock {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    glass_from: u32,
    index_count: u32,
    center: DVec3,
    axes: [Vec3; 3],
}

pub struct RemarkableLayer {
    solid: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
}

impl RemarkableBlock {
    pub fn upload(gpu: &Gpu, mesh: &RemarkableMesh) -> Option<Self> {
        (!mesh.indices.is_empty()).then(|| Self {
            vertices: gpu.vertex_buffer(&mesh.vertices),
            indices: gpu.index_buffer(&mesh.indices),
            glass_from: mesh.glass_from,
            index_count: mesh.indices.len() as u32,
            center: mesh.center,
            axes: mesh.axes.map(|axis| axis.as_vec3()),
        })
    }

    pub fn bytes(&self) -> u64 {
        self.vertices.size() + self.indices.size()
    }
}

impl RemarkableLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let vertex_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32, 2 => Snorm8x4, 3 => Uint8x4, 4 => Float32x4
        ];
        let instance_attributes = wgpu::vertex_attr_array![
            5 => Float32x3, 6 => Float32x3, 7 => Float32x3, 8 => Float32x3
        ];
        let pipeline = |entry, surface| {
            factory.build(PipelineSpec {
                source: entry,
                uses_tiles: false,
                buffers: &[
                    Some(vertex_layout::<RemarkableVertex>(&vertex_attributes)),
                    Some(instance_layout::<Instance>(&instance_attributes)),
                ],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                surface,
            })
        };
        Self {
            solid: pipeline(
                concat!(
                    include_str!("../shaders/remarkable.wgsl"),
                    include_str!("../shaders/remarkable_solid.wgsl")
                ),
                SurfaceKind::Opaque,
            ),
            glass: pipeline(
                concat!(
                    include_str!("../shaders/remarkable.wgsl"),
                    include_str!("../shaders/remarkable_glass.wgsl")
                ),
                SurfaceKind::Overlay,
            ),
        }
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        blocks: &[&RemarkableBlock],
    ) {
        Self::draw_parts(gpu, pass, eye, blocks, &self.solid, |block| {
            0..block.glass_from
        });
    }

    pub fn draw_glass(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        blocks: &[&RemarkableBlock],
    ) {
        Self::draw_parts(gpu, pass, eye, blocks, &self.glass, |block| {
            block.glass_from..block.index_count
        });
    }

    fn draw_parts(
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        blocks: &[&RemarkableBlock],
        pipeline: &wgpu::RenderPipeline,
        range: impl Fn(&RemarkableBlock) -> std::ops::Range<u32>,
    ) {
        for block in blocks.iter().filter(|block| !range(block).is_empty()) {
            let [east, north, up] = block.axes;
            let instance = Instance {
                offset: (block.center - eye).as_vec3(),
                east,
                north,
                up,
            };
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, block.vertices.slice(..));
            pass.set_vertex_buffer(1, gpu.vertex_buffer(&[instance]).slice(..));
            pass.set_index_buffer(block.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(range(block), 0, 0..1);
        }
    }
}
