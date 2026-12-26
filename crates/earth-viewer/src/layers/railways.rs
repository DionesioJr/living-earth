use bytemuck::{Pod, Zeroable};
use earth_core::cells::{self, Cell};
use earth_core::railways::{RailVertex, RailwayMesh};
use glam::{DVec3, Vec2, Vec3};

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::railways::QUALITY;
use crate::renderer::Gpu;
use crate::stats;
use crate::visibility::Sight;

const CELL_MARGIN_M: f32 = 5.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    offset: Vec3,
    east: Vec3,
    north: Vec3,
    up: Vec3,
    fade: Vec2,
}

pub struct RailwayBlock {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    cells: Vec<Cell>,
    center: DVec3,
    axes: [Vec3; 3],
}

pub struct RailwayLayer {
    pipeline: wgpu::RenderPipeline,
}

impl RailwayBlock {
    pub fn upload(gpu: &Gpu, mut mesh: RailwayMesh) -> Option<Self> {
        let vertices = &mesh.vertices;
        let cells = cells::group(&mut mesh.indices, 0, [Vec3::X, Vec3::Y], |index| {
            let vertex = &vertices[index as usize];
            Vec3::from(vertex.position) + Vec3::Z * vertex.ground
        });
        (!mesh.indices.is_empty()).then(|| Self {
            vertices: gpu.vertex_buffer(&mesh.vertices),
            indices: gpu.index_buffer(&mesh.indices),
            cells,
            center: mesh.center,
            axes: mesh.axes.map(|axis| axis.as_vec3()),
        })
    }

    pub fn bytes(&self) -> u64 {
        self.vertices.size() + self.indices.size()
    }
}

impl RailwayLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let vertex_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32, 2 => Snorm8x4, 3 => Unorm8x4, 4 => Float32x2
        ];
        let instance_attributes = wgpu::vertex_attr_array![
            5 => Float32x3, 6 => Float32x3, 7 => Float32x3, 8 => Float32x3, 9 => Float32x2
        ];
        Self {
            pipeline: factory.build(PipelineSpec {
                source: include_str!("../shaders/railways.wgsl"),
                uses_tiles: false,
                buffers: &[
                    Some(vertex_layout::<RailVertex>(&vertex_attributes)),
                    Some(instance_layout::<Instance>(&instance_attributes)),
                ],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                surface: SurfaceKind::Opaque,
            }),
        }
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        sight: &Sight,
        blocks: &[&RailwayBlock],
    ) {
        if blocks.is_empty() {
            return;
        }
        let instances: Vec<Instance> = blocks
            .iter()
            .map(|block| {
                let [east, north, up] = block.axes;
                Instance {
                    offset: (block.center - sight.eye).as_vec3(),
                    east,
                    north,
                    up,
                    fade: Vec2::from_array(QUALITY.fade_m),
                }
            })
            .collect();
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&instances).slice(..));
        for (index, block) in (0_u32..).zip(blocks) {
            let runs = sight.runs(block.center, block.axes, &block.cells, CELL_MARGIN_M);
            if runs.is_empty() {
                continue;
            }
            pass.set_vertex_buffer(0, block.vertices.slice(..));
            pass.set_index_buffer(block.indices.slice(..), wgpu::IndexFormat::Uint32);
            for run in runs {
                stats::draw_indexed(pass, run, 0, index..index + 1);
            }
        }
    }
}
