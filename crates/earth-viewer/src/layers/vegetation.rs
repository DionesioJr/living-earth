mod leaves;
mod models;
mod random;

use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};
use earth_core::vegetation::{Species, TreeBlock, TreeGroup, TreeInstance};
use glam::{DVec3, Vec3};

use self::models::{Library, ModelVertex, Shape};
use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::camera::{Pose, VERTICAL_FOV};
use crate::renderer::Gpu;

const NEAR_END_M: f32 = 90.0;
const MIDDLE_END_M: f32 = 330.0;
const FADE_SHARE: f32 = 0.2;
const ALWAYS: f32 = 1.0e9;
const BANDS: usize = 3;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ClusterInstance {
    offset: Vec3,
    height_reach: f32,
    east: Vec3,
    north: Vec3,
    up: Vec3,
    fade: [f32; 4],
    widening: f32,
}

pub struct TreeCluster {
    trees: wgpu::Buffer,
    groups: Vec<TreeGroup>,
    detail: usize,
    center: DVec3,
    axes: [Vec3; 3],
    reach: DVec3,
}

pub struct VegetationLayer {
    trees: wgpu::RenderPipeline,
    shadows: wgpu::RenderPipeline,
    casters: wgpu::RenderPipeline,
    library: Library,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    leaves: wgpu::BindGroup,
}

struct Band {
    shape: Shape,
    start_m: f32,
    end_m: f32,
    thinning: u32,
}

struct Visible<'a> {
    cluster: &'a TreeCluster,
    group: &'a TreeGroup,
    instance: u64,
    nearest_m: f32,
    farthest_m: f32,
}

const fn band(shape: Shape, start_m: f32, end_m: f32) -> Band {
    Band {
        shape,
        start_m,
        end_m,
        thinning: 1,
    }
}

fn bands(detail: usize, species: Species) -> &'static [Band] {
    const CLOSE: [Band; BANDS] = [
        band(Shape::Near, -ALWAYS, NEAR_END_M),
        band(Shape::Middle, NEAR_END_M, MIDDLE_END_M),
        Band {
            thinning: 2,
            ..band(Shape::Dome, MIDDLE_END_M, ALWAYS)
        },
    ];
    const PALM: [Band; 2] = [
        band(Shape::Near, -ALWAYS, NEAR_END_M),
        band(Shape::Middle, NEAR_END_M, ALWAYS),
    ];
    const FAR_PALM: [Band; 1] = [band(Shape::Middle, -ALWAYS, ALWAYS)];
    const DOME: [Band; 1] = [band(Shape::Dome, -ALWAYS, ALWAYS)];
    const CONE: [Band; 1] = [band(Shape::Cone, -ALWAYS, ALWAYS)];
    match (detail, species) {
        (0, Species::Palm) => &PALM,
        (0, _) => &CLOSE,
        (_, Species::Palm) => &FAR_PALM,
        (1, _) => &DOME,
        _ => &CONE,
    }
}

fn fade(band: &Band) -> [f32; 4] {
    let width = |edge: f32| {
        if edge.abs() < ALWAYS {
            edge * FADE_SHARE
        } else {
            1.0
        }
    };
    [
        band.start_m,
        width(band.start_m),
        band.end_m,
        width(band.end_m),
    ]
}

impl TreeCluster {
    pub fn upload(gpu: &Gpu, block: TreeBlock, detail: usize) -> Option<Self> {
        let [east, north, up] = block.axes;
        (!block.trees.is_empty()).then(|| Self {
            trees: gpu.vertex_buffer(&block.trees),
            groups: block.groups,
            detail,
            center: block.center,
            axes: [east * block.reach.x, north * block.reach.y, up].map(|axis| axis.as_vec3()),
            reach: block.reach,
        })
    }

    pub fn bytes(&self) -> u64 {
        self.trees.size()
    }

    fn position(&self, group: &TreeGroup, eye: DVec3) -> DVec3 {
        let [east, north, up] = self.axes.map(|axis| axis.as_dvec3());
        let middle = group.middle;
        self.center - eye
            + east * (middle.x / self.reach.x)
            + north * (middle.y / self.reach.y)
            + up * middle.z
    }
}

fn is_in_view(pose: &Pose, aspect: f32, position: DVec3, radius: f64) -> bool {
    let distance = position.length();
    if distance <= radius {
        return true;
    }
    let half_diagonal =
        ((VERTICAL_FOV / 2.0).tan() * f64::from(1.0 + aspect * aspect).sqrt()).atan();
    let widest = (half_diagonal + (radius / distance).asin()).min(f64::from(TAU) / 2.0);
    position.dot(pose.forward) >= distance * widest.cos()
}

impl VegetationLayer {
    pub fn new(factory: &PipelineFactory, gpu: &Gpu) -> Self {
        use wgpu::util::DeviceExt;
        let model_attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 9 => Float32x4, 10 => Float32x4, 11 => Float32x2
        ];
        let tree_attributes =
            wgpu::vertex_attr_array![1 => Snorm16x4, 2 => Unorm8x4, 8 => Snorm8x4];
        let cluster_attributes = wgpu::vertex_attr_array![
            3 => Float32x3, 4 => Float32, 5 => Float32x3, 6 => Float32x3, 7 => Float32x3,
            12 => Float32x4, 13 => Float32
        ];
        let pipeline = |factory: &PipelineFactory, surface| {
            factory.build(PipelineSpec {
                source: include_str!("../shaders/vegetation.wgsl"),
                uses_tiles: true,
                buffers: &[
                    Some(vertex_layout::<ModelVertex>(&model_attributes)),
                    Some(instance_layout::<TreeInstance>(&tree_attributes)),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: 0,
                        ..instance_layout::<ClusterInstance>(&cluster_attributes)
                    }),
                ],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                surface,
            })
        };
        let library = Library::build();
        let buffer = |contents: &[u8], usage| {
            factory
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("tree models"),
                    contents,
                    usage,
                })
        };
        let atlas = leaves::atlas(&gpu.device, &gpu.queue);
        let leaves = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("leaves"),
            layout: &gpu.tile_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&gpu.tile_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&atlas),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&atlas),
                },
            ],
        });
        Self {
            trees: pipeline(factory, SurfaceKind::Cutout),
            shadows: pipeline(factory, SurfaceKind::Overlay),
            casters: pipeline(&factory.casting(), SurfaceKind::Cutout),
            vertices: buffer(
                bytemuck::cast_slice(&library.models.vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                bytemuck::cast_slice(&library.models.indices),
                wgpu::BufferUsages::INDEX,
            ),
            library,
            leaves,
        }
    }

    pub fn draw_casters(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        clusters: &[&TreeCluster],
        cascade: usize,
        reaches: impl Fn(DVec3, f64) -> bool,
    ) {
        if clusters.is_empty() {
            return;
        }
        let always = fade(&band(Shape::Middle, -ALWAYS, ALWAYS));
        let instances: Vec<ClusterInstance> = clusters
            .iter()
            .map(|cluster| {
                let [east, north, up] = cluster.axes;
                ClusterInstance {
                    offset: (cluster.center - eye).as_vec3(),
                    height_reach: cluster.reach.z as f32,
                    east,
                    north,
                    up,
                    fade: always,
                    widening: 1.0,
                }
            })
            .collect();
        let instances = gpu.vertex_buffer(&instances);
        pass.set_pipeline(&self.casters);
        pass.set_bind_group(1, &self.leaves, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        let stride = size_of::<ClusterInstance>() as u64;
        for (at, cluster) in (0_u64..).zip(clusters) {
            pass.set_vertex_buffer(1, cluster.trees.slice(..));
            pass.set_vertex_buffer(2, instances.slice(at * stride..(at + 1) * stride));
            for group in &cluster.groups {
                if !reaches(cluster.position(group, eye), group.radius_m) {
                    continue;
                }
                let shape = if cascade < 2 || group.species == Species::Palm {
                    Shape::Middle
                } else {
                    Shape::Dome
                };
                let part = self.library.part(group.species, shape);
                let trees = group.first..group.first + group.count;
                pass.draw_indexed(part.indices.clone(), 0, trees);
            }
        }
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        pose: &Pose,
        aspect: f32,
        clusters: &[&TreeCluster],
    ) {
        let mut instances = Vec::new();
        let mut visible = Vec::new();
        for cluster in clusters {
            let first = instances.len();
            let [east, north, up] = cluster.axes;
            for species in [Species::Mango, Species::Palm] {
                let bands = bands(cluster.detail, species);
                instances.extend((0..BANDS).map(|index| ClusterInstance {
                    offset: (cluster.center - pose.eye).as_vec3(),
                    height_reach: cluster.reach.z as f32,
                    east,
                    north,
                    up,
                    fade: fade(&bands[index.min(bands.len() - 1)]),
                    widening: (bands[index.min(bands.len() - 1)].thinning as f32).sqrt(),
                }));
            }
            for group in &cluster.groups {
                let position = cluster.position(group, pose.eye);
                if is_in_view(pose, aspect, position, group.radius_m) {
                    let distance = position.length();
                    let palm = usize::from(group.species == Species::Palm);
                    visible.push(Visible {
                        cluster,
                        group,
                        instance: (first + palm * BANDS) as u64,
                        nearest_m: (distance - group.radius_m) as f32,
                        farthest_m: (distance + group.radius_m) as f32,
                    });
                }
            }
        }
        if visible.is_empty() {
            return;
        }
        visible.sort_by(|a, b| a.nearest_m.total_cmp(&b.nearest_m));
        let instances = gpu.vertex_buffer(&instances);
        pass.set_bind_group(1, &self.leaves, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        let stride = size_of::<ClusterInstance>() as u64;
        let draw =
            |pass: &mut wgpu::RenderPass, seen: &Visible, band: u64, count, part: &models::Part| {
                let at = (seen.instance + band) * stride;
                pass.set_vertex_buffer(1, seen.cluster.trees.slice(..));
                pass.set_vertex_buffer(2, instances.slice(at..at + stride));
                let first = seen.group.first;
                pass.draw_indexed(part.indices.clone(), 0, first..first + count);
            };
        pass.set_pipeline(&self.shadows);
        for seen in &visible {
            if seen.cluster.detail == 0 && seen.nearest_m < NEAR_END_M {
                draw(pass, seen, 0, seen.group.count, &self.library.shadow);
            }
        }
        pass.set_pipeline(&self.trees);
        for seen in &visible {
            let bands = bands(seen.cluster.detail, seen.group.species);
            for (index, band) in (0..).zip(bands) {
                let fade = fade(band);
                if seen.farthest_m >= band.start_m && seen.nearest_m < band.end_m + fade[3] {
                    let part = self.library.part(seen.group.species, band.shape);
                    let count = seen.group.count.div_ceil(band.thinning);
                    draw(pass, seen, index, count, part);
                }
            }
        }
    }
}
