use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec4};

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;

pub mod material {
    pub const PAINT: f32 = 0.0;
    pub const GLASS: f32 = 1.0;
    pub const TRIM: f32 = 2.0;
    pub const METAL: f32 = 3.0;
    pub const HEADLIGHT: f32 = 4.0;
    pub const TAIL: f32 = 5.0;
    pub const REVERSING: f32 = 6.0;
    pub const CABIN: f32 = 7.0;
    pub const GLOW: f32 = 8.0;
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct CarVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    pub material: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GlowVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub kind: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    model: Mat4,
    flags: Vec4,
}

#[derive(Clone, Copy)]
pub enum Part {
    Shell,
    Hood,
    Cockpit,
    SteeringWheel,
    Wheel,
}

pub struct CarScene {
    pub parts: Vec<(Part, Mat4)>,
    pub screen: Vec<CarVertex>,
    pub body: Mat4,
    pub flags: Vec4,
    pub shadow: Vec<GlowVertex>,
    pub beam: Vec<GlowVertex>,
}

struct Mesh {
    vertices: wgpu::Buffer,
    count: u32,
}

pub struct CarLayer {
    pipeline: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    meshes: [Mesh; 5],
}

impl CarLayer {
    pub fn new(factory: &PipelineFactory, gpu: &Gpu, meshes: [&[CarVertex]; 5]) -> Self {
        let vertex_attributes =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32];
        let instance_attributes = wgpu::vertex_attr_array![
            4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4
        ];
        let glow_attributes =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32];
        Self {
            pipeline: factory.build(PipelineSpec {
                source: include_str!("../shaders/car.wgsl"),
                uses_tiles: false,
                buffers: &[
                    Some(vertex_layout::<CarVertex>(&vertex_attributes)),
                    Some(instance_layout::<Instance>(&instance_attributes)),
                ],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                surface: SurfaceKind::Opaque,
            }),
            glow: factory.build(PipelineSpec {
                source: include_str!("../shaders/car_glow.wgsl"),
                uses_tiles: false,
                buffers: &[Some(vertex_layout::<GlowVertex>(&glow_attributes))],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                surface: SurfaceKind::Overlay,
            }),
            meshes: meshes.map(|vertices| Mesh {
                vertices: gpu.vertex_buffer(vertices),
                count: vertices.len() as u32,
            }),
        }
    }

    pub fn draw(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass, scene: Option<&CarScene>) {
        let Some(scene) = scene else {
            return;
        };
        let instances: Vec<Instance> = scene
            .parts
            .iter()
            .map(|(_, model)| *model)
            .chain([scene.body])
            .map(|model| Instance {
                model,
                flags: scene.flags,
            })
            .collect();
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&instances).slice(..));
        for (index, (part, _)) in (0_u32..).zip(&scene.parts) {
            let mesh = &self.meshes[*part as usize];
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.draw(0..mesh.count, index..index + 1);
        }
        if !scene.screen.is_empty() {
            let body = scene.parts.len() as u32;
            pass.set_vertex_buffer(0, gpu.vertex_buffer(&scene.screen).slice(..));
            pass.draw(0..scene.screen.len() as u32, body..body + 1);
        }
    }

    pub fn draw_glow(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass, scene: Option<&CarScene>) {
        let Some(scene) = scene else {
            return;
        };
        for glow in [&scene.shadow, &scene.beam] {
            if !glow.is_empty() {
                pass.set_pipeline(&self.glow);
                pass.set_vertex_buffer(0, gpu.vertex_buffer(glow).slice(..));
                pass.draw(0..glow.len() as u32, 0..1);
            }
        }
    }
}
