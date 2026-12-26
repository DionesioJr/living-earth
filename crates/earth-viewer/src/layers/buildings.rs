use bytemuck::{Pod, Zeroable};
use earth_core::buildings::{BuildingMesh, BuildingVertex};
use glam::{DVec3, Vec3};

use super::facades::{FacadeView, Facades};
use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlockInstance {
    offset: Vec3,
    height_reach: f32,
    east: Vec3,
    north: Vec3,
    up: Vec3,
}

pub struct BuildingBlock {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    center: DVec3,
    axes: [Vec3; 3],
    height_reach: f32,
}

pub struct BuildingLayer {
    pipeline: wgpu::RenderPipeline,
    facades: Facades,
}

impl BuildingBlock {
    pub fn upload(gpu: &Gpu, mesh: &BuildingMesh) -> Option<Self> {
        let [east, north, up] = mesh.axes;
        (!mesh.indices.is_empty()).then(|| Self {
            vertices: gpu.vertex_buffer(&mesh.vertices),
            indices: gpu.index_buffer(&mesh.indices),
            index_count: mesh.indices.len() as u32,
            center: mesh.center,
            axes: [east * mesh.reach.x, north * mesh.reach.y, up].map(|axis| axis.as_vec3()),
            height_reach: mesh.reach.z as f32,
        })
    }

    pub fn bytes(&self) -> u64 {
        self.vertices.size() + self.indices.size()
    }

    pub fn triangle_count(&self) -> usize {
        self.index_count as usize / 3
    }
}

impl BuildingLayer {
    pub fn new(factory: &PipelineFactory, gpu: &Gpu) -> Self {
        let facades = Facades::new(gpu);
        let vertex_attributes = wgpu::vertex_attr_array![
            0 => Snorm16x4, 1 => Snorm8x4, 7 => Unorm8x4, 8 => Uint16x4
        ];
        let block_attributes = wgpu::vertex_attr_array![
            2 => Float32x3, 3 => Float32, 4 => Float32x3, 5 => Float32x3, 6 => Float32x3
        ];
        Self {
            pipeline: factory.build_with(
                PipelineSpec {
                    source: concat!(
                        include_str!("../shaders/facades.wgsl"),
                        include_str!("../shaders/facades_historic.wgsl"),
                        include_str!("../shaders/facades_house.wgsl"),
                        include_str!("../shaders/buildings.wgsl")
                    ),
                    uses_tiles: false,
                    buffers: &[
                        Some(vertex_layout::<BuildingVertex>(&vertex_attributes)),
                        Some(instance_layout::<BlockInstance>(&block_attributes)),
                    ],
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: Some(wgpu::Face::Back),
                    surface: SurfaceKind::Opaque,
                },
                &facades.layout,
            ),
            facades,
        }
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        blocks: &[&BuildingBlock],
        view: FacadeView<'_>,
    ) {
        if blocks.is_empty() {
            return;
        }
        let instances: Vec<BlockInstance> = blocks
            .iter()
            .map(|block| BlockInstance {
                offset: (block.center - eye).as_vec3(),
                height_reach: block.height_reach,
                east: block.axes[0],
                north: block.axes[1],
                up: block.axes[2],
            })
            .collect();
        self.facades.prepare(gpu, view);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &self.facades.group, &[]);
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&instances).slice(..));
        for (index, block) in (0_u32..).zip(blocks) {
            pass.set_vertex_buffer(0, block.vertices.slice(..));
            pass.set_index_buffer(block.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..block.index_count, 0, index..index + 1);
        }
    }
}
