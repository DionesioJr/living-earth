use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout};
use crate::renderer::Gpu;

const VERTICES_PER_SEGMENT: u32 = 6;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct RoadSegment {
    pub start: Vec3,
    pub start_height: f32,
    pub end: Vec3,
    pub end_height: f32,
    pub kind: u32,
}

impl RoadSegment {
    pub fn kind_of(rank: u8, is_far: bool) -> u32 {
        u32::from(rank) | u32::from(is_far) << 8
    }

    pub fn town_kind(rank: u8) -> u32 {
        u32::from(rank) | 1 << 10
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlockPlace {
    offset: Vec3,
    center: Vec3,
}

pub struct RoadLines {
    segments: wgpu::Buffer,
    count: u32,
    center: DVec3,
}

pub struct WorldRoadLayer {
    pipeline: wgpu::RenderPipeline,
}

impl RoadLines {
    pub fn upload(gpu: &Gpu, center: DVec3, segments: &[RoadSegment]) -> Option<Self> {
        (!segments.is_empty()).then(|| Self {
            segments: gpu.vertex_buffer(segments),
            count: segments.len() as u32,
            center,
        })
    }

    pub fn bytes(&self) -> u64 {
        self.segments.size()
    }
}

impl WorldRoadLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let segment_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32, 2 => Float32x3, 3 => Float32, 4 => Uint32
        ];
        let offset_attributes = wgpu::vertex_attr_array![5 => Float32x3, 6 => Float32x3];
        let mut offsets = instance_layout::<BlockPlace>(&offset_attributes);
        offsets.array_stride = 0;
        let pipeline = factory.build(PipelineSpec {
            source: include_str!("../shaders/world_roads.wgsl"),
            uses_tiles: false,
            buffers: &[
                Some(instance_layout::<RoadSegment>(&segment_attributes)),
                Some(offsets),
            ],
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            surface: SurfaceKind::Overlay,
        });
        Self { pipeline }
    }

    pub fn draw(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass, eye: DVec3, blocks: &[&RoadLines]) {
        if blocks.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        for block in blocks {
            let place = BlockPlace {
                offset: (block.center - eye).as_vec3(),
                center: block.center.as_vec3(),
            };
            pass.set_vertex_buffer(0, block.segments.slice(..));
            pass.set_vertex_buffer(1, gpu.vertex_buffer(&[place]).slice(..));
            pass.draw(0..VERTICES_PER_SEGMENT, 0..block.count);
        }
    }
}
