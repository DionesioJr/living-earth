use bytemuck::{Pod, Zeroable};
use earth_core::airports::{AirportMesh, AirportVertex};
use glam::{DVec3, Vec3};

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PavementInstance {
    offset: Vec3,
    height_reach: f32,
    east: Vec3,
    north: Vec3,
    up: Vec3,
}

pub struct AirportPavement {
    vertices: wgpu::Buffer,
    vertex_count: u32,
    center: DVec3,
    axes: [Vec3; 3],
    height_reach: f32,
}

pub struct AirportLayer {
    pipeline: wgpu::RenderPipeline,
}

impl AirportPavement {
    pub fn upload(gpu: &Gpu, mesh: &AirportMesh) -> Option<Self> {
        let [east, north, up] = mesh.axes;
        (!mesh.vertices.is_empty()).then(|| Self {
            vertices: gpu.vertex_buffer(&mesh.vertices),
            vertex_count: mesh.vertices.len() as u32,
            center: mesh.center,
            axes: [east * mesh.reach.x, north * mesh.reach.y, up].map(|axis| axis.as_vec3()),
            height_reach: mesh.reach.z as f32,
        })
    }

    pub fn bytes(&self) -> u64 {
        self.vertices.size()
    }
}

impl AirportLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let vertex_attributes = wgpu::vertex_attr_array![0 => Snorm16x4];
        let instance_attributes = wgpu::vertex_attr_array![
            2 => Float32x3, 3 => Float32, 4 => Float32x3, 5 => Float32x3, 6 => Float32x3
        ];
        Self {
            pipeline: factory.build(PipelineSpec {
                source: concat!(
                    include_str!("../shaders/ground.wgsl"),
                    include_str!("../shaders/airports.wgsl")
                ),
                uses_tiles: false,
                buffers: &[
                    Some(vertex_layout::<AirportVertex>(&vertex_attributes)),
                    Some(instance_layout::<PavementInstance>(&instance_attributes)),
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
        pavements: &[&AirportPavement],
    ) {
        if pavements.is_empty() {
            return;
        }
        let instances: Vec<PavementInstance> = pavements
            .iter()
            .map(|pavement| PavementInstance {
                offset: (pavement.center - eye).as_vec3(),
                height_reach: pavement.height_reach,
                east: pavement.axes[0],
                north: pavement.axes[1],
                up: pavement.axes[2],
            })
            .collect();
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&instances).slice(..));
        for (index, pavement) in (0_u32..).zip(pavements) {
            pass.set_vertex_buffer(0, pavement.vertices.slice(..));
            pass.draw(0..pavement.vertex_count, index..index + 1);
        }
    }
}
