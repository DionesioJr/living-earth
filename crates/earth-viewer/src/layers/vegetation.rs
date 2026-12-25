use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};
use earth_core::vegetation::{TreeBlock, TreeInstance};
use glam::{DVec3, Vec3, Vec4};

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;

const TRUNK_TOP: f32 = 0.45;
const TRUNK_RADIUS: f32 = 0.07;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ClusterInstance {
    offset: Vec3,
    height_reach: f32,
    east: Vec3,
    north: Vec3,
    up: Vec3,
}

pub struct TreeCluster {
    trees: wgpu::Buffer,
    tree_count: u32,
    shape: usize,
    center: DVec3,
    axes: [Vec3; 3],
    height_reach: f32,
}

struct TreeShape {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

pub struct VegetationLayer {
    pipeline: wgpu::RenderPipeline,
    shapes: [TreeShape; 3],
}

#[derive(Default)]
struct ShapeBuilder {
    vertices: Vec<Vec4>,
    indices: Vec<u32>,
}

impl TreeCluster {
    pub fn upload(gpu: &Gpu, block: &TreeBlock, shape: usize) -> Option<Self> {
        let [east, north, up] = block.axes;
        (!block.trees.is_empty()).then(|| Self {
            trees: gpu.vertex_buffer(&block.trees),
            tree_count: block.trees.len() as u32,
            shape,
            center: block.center,
            axes: [east * block.reach.x, north * block.reach.y, up].map(|axis| axis.as_vec3()),
            height_reach: block.reach.z as f32,
        })
    }

    pub fn bytes(&self) -> u64 {
        self.trees.size()
    }
}

impl ShapeBuilder {
    fn ring(&mut self, sides: u32, radius: f32, height: f32, is_crown: f32) -> u32 {
        let first = self.vertices.len() as u32;
        self.vertices.extend((0..sides).map(|side| {
            let (sin, cos) = (TAU * side as f32 / sides as f32).sin_cos();
            Vec4::new(cos * radius, sin * radius, height, is_crown)
        }));
        first
    }

    fn band(&mut self, sides: u32, lower: u32, upper: u32) {
        for side in 0..sides {
            let next = (side + 1) % sides;
            self.indices.extend([
                lower + side,
                lower + next,
                upper + next,
                lower + side,
                upper + next,
                upper + side,
            ]);
        }
    }

    fn cap(&mut self, sides: u32, ring: u32, height: f32) {
        let tip = self.vertices.len() as u32;
        self.vertices.push(Vec4::new(0.0, 0.0, height, 1.0));
        for side in 0..sides {
            self.indices
                .extend([ring + side, ring + (side + 1) % sides, tip]);
        }
    }

    fn near() -> Self {
        let mut shape = Self::default();
        let foot = shape.ring(3, TRUNK_RADIUS, 0.0, 0.0);
        let fork = shape.ring(3, TRUNK_RADIUS, TRUNK_TOP, 0.0);
        shape.band(3, foot, fork);
        let lower = shape.ring(5, 1.0, 0.45, 1.0);
        let upper = shape.ring(5, 0.72, 0.82, 1.0);
        shape.band(5, lower, upper);
        shape.cap(5, upper, 1.0);
        shape
    }

    fn middle() -> Self {
        let mut shape = Self::default();
        let lower = shape.ring(4, 1.0, 0.40, 1.0);
        let upper = shape.ring(4, 0.65, 0.85, 1.0);
        shape.band(4, lower, upper);
        shape.cap(4, upper, 1.0);
        shape
    }

    fn far() -> Self {
        let mut shape = Self::default();
        let base = shape.ring(4, 1.0, 0.30, 1.0);
        shape.cap(4, base, 1.0);
        shape
    }

    fn upload(self, device: &wgpu::Device) -> TreeShape {
        use wgpu::util::DeviceExt;
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("tree shape"),
                contents,
                usage,
            })
        };
        TreeShape {
            vertices: buffer(
                bytemuck::cast_slice(&self.vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                bytemuck::cast_slice(&self.indices),
                wgpu::BufferUsages::INDEX,
            ),
            index_count: self.indices.len() as u32,
        }
    }
}

impl VegetationLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let shape_attributes = wgpu::vertex_attr_array![0 => Float32x4];
        let tree_attributes =
            wgpu::vertex_attr_array![1 => Snorm16x4, 2 => Unorm8x4, 8 => Snorm8x4];
        let cluster_attributes = wgpu::vertex_attr_array![
            3 => Float32x3, 4 => Float32, 5 => Float32x3, 6 => Float32x3, 7 => Float32x3
        ];
        Self {
            pipeline: factory.build(PipelineSpec {
                source: include_str!("../shaders/vegetation.wgsl"),
                uses_tiles: false,
                buffers: &[
                    Some(vertex_layout::<Vec4>(&shape_attributes)),
                    Some(instance_layout::<TreeInstance>(&tree_attributes)),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: 0,
                        ..instance_layout::<ClusterInstance>(&cluster_attributes)
                    }),
                ],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                surface: SurfaceKind::Opaque,
            }),
            shapes: [
                ShapeBuilder::near(),
                ShapeBuilder::middle(),
                ShapeBuilder::far(),
            ]
            .map(|shape| shape.upload(factory.device)),
        }
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        clusters: &[&TreeCluster],
    ) {
        if clusters.is_empty() {
            return;
        }
        let instances: Vec<ClusterInstance> = clusters
            .iter()
            .map(|cluster| ClusterInstance {
                offset: (cluster.center - eye).as_vec3(),
                height_reach: cluster.height_reach,
                east: cluster.axes[0],
                north: cluster.axes[1],
                up: cluster.axes[2],
            })
            .collect();
        let instances = gpu.vertex_buffer(&instances);
        let stride = size_of::<ClusterInstance>() as u64;
        pass.set_pipeline(&self.pipeline);
        for (index, cluster) in (0_u64..).zip(clusters) {
            let shape = &self.shapes[cluster.shape];
            pass.set_vertex_buffer(0, shape.vertices.slice(..));
            pass.set_index_buffer(shape.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_vertex_buffer(1, cluster.trees.slice(..));
            pass.set_vertex_buffer(2, instances.slice(index * stride..(index + 1) * stride));
            pass.draw_indexed(0..shape.index_count, 0, 0..cluster.tree_count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_face_of_a_tree_points_outwards() {
        for shape in [
            ShapeBuilder::near(),
            ShapeBuilder::middle(),
            ShapeBuilder::far(),
        ] {
            for triangle in shape.indices.as_chunks::<3>().0 {
                let [a, b, c] = triangle.map(|index| shape.vertices[index as usize].truncate());
                let facing = (b - a).cross(c - a);
                let middle = (a + b + c) / 3.0;
                assert!(facing.dot(middle.with_z(0.0)) > 0.0);
            }
        }
    }

    #[test]
    fn trees_stay_cheap() {
        let triangles = [
            ShapeBuilder::near(),
            ShapeBuilder::middle(),
            ShapeBuilder::far(),
        ]
        .map(|shape| shape.indices.len() / 3);
        assert_eq!(triangles, [21, 12, 4]);
    }
}
