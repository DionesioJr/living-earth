use bytemuck::{Pod, Zeroable};
use earth_core::streets::{StreetMesh, StreetVertex};
use glam::{DVec3, Vec3};

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RibbonInstance {
    offset: Vec3,
    height_reach: f32,
    east: Vec3,
    north: Vec3,
    up: Vec3,
}

pub struct StreetRibbons {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    center: DVec3,
    axes: [Vec3; 3],
    height_reach: f32,
}

pub struct StreetLayer {
    pipeline: wgpu::RenderPipeline,
}

impl StreetRibbons {
    pub fn upload(gpu: &Gpu, mesh: &StreetMesh) -> Option<Self> {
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
}

impl StreetLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let vertex_attributes = wgpu::vertex_attr_array![0 => Snorm16x4, 1 => Snorm8x4];
        let ribbon_attributes = wgpu::vertex_attr_array![
            2 => Float32x3, 3 => Float32, 4 => Float32x3, 5 => Float32x3, 6 => Float32x3
        ];
        Self {
            pipeline: factory.build(PipelineSpec {
                source: include_str!("../shaders/streets.wgsl"),
                uses_tiles: false,
                buffers: &[
                    Some(vertex_layout::<StreetVertex>(&vertex_attributes)),
                    Some(instance_layout::<RibbonInstance>(&ribbon_attributes)),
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
        eye: DVec3,
        ribbons: &[&StreetRibbons],
    ) {
        if ribbons.is_empty() {
            return;
        }
        let instances: Vec<RibbonInstance> = ribbons
            .iter()
            .map(|ribbon| RibbonInstance {
                offset: (ribbon.center - eye).as_vec3(),
                height_reach: ribbon.height_reach,
                east: ribbon.axes[0],
                north: ribbon.axes[1],
                up: ribbon.axes[2],
            })
            .collect();
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&instances).slice(..));
        for (index, ribbon) in (0_u32..).zip(ribbons) {
            pass.set_vertex_buffer(0, ribbon.vertices.slice(..));
            pass.set_index_buffer(ribbon.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..ribbon.index_count, 0, index..index + 1);
        }
    }
}
