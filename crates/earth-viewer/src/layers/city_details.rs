mod wires;

use bytemuck::{Pod, Zeroable};
use earth_core::city_details::{DetailMesh, DetailPlacement, DetailVertex, PropKind, models};
use glam::{DVec3, Vec3, Vec4};

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;

const POOL_REACH_M: f64 = 380.0;
const POOL_HEIGHT_M: f32 = 0.28;
const WIRES_REACH_M: f64 = 1_300.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    offset: Vec3,
    east: Vec3,
    north: Vec3,
    up: Vec3,
    place: Vec4,
    turn: Vec4,
}

pub struct CityDetailsBlock {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    upright_from: u32,
    center: DVec3,
    axes: [Vec3; 3],
    placements: Vec<DetailPlacement>,
    wires: Option<(wgpu::Buffer, u32)>,
}

pub struct CityDetailsLayer {
    solid: wgpu::RenderPipeline,
    pools: wgpu::RenderPipeline,
    cables: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    ranges: Vec<std::ops::Range<u32>>,
    shelter: std::ops::Range<u32>,
    light_pool: std::ops::Range<u32>,
}

#[derive(Default)]
struct Batches {
    instances: Vec<Instance>,
    draws: Vec<(std::ops::Range<u32>, std::ops::Range<u32>)>,
}

impl Batches {
    fn add(&mut self, range: &std::ops::Range<u32>, found: impl Iterator<Item = Instance>) {
        let first = self.instances.len() as u32;
        self.instances.extend(found);
        let last = self.instances.len() as u32;
        if last > first {
            self.draws.push((range.clone(), first..last));
        }
    }
}

impl CityDetailsBlock {
    pub fn upload(gpu: &Gpu, mesh: DetailMesh) -> Option<Self> {
        let is_empty =
            mesh.indices.is_empty() && mesh.placements.is_empty() && mesh.wires.is_empty();
        (!is_empty).then(|| {
            let placeholder = [DetailVertex::zeroed()];
            let has_mesh = !mesh.indices.is_empty();
            Self {
                vertices: gpu.vertex_buffer(if has_mesh {
                    &mesh.vertices
                } else {
                    &placeholder
                }),
                indices: gpu.index_buffer(if has_mesh { &mesh.indices } else { &[0] }),
                index_count: mesh.indices.len() as u32,
                upright_from: mesh.upright_from,
                center: mesh.center,
                axes: mesh.axes.map(|axis| axis.as_vec3()),
                placements: mesh.placements,
                wires: (!mesh.wires.is_empty())
                    .then(|| (gpu.vertex_buffer(&mesh.wires), mesh.wires.len() as u32)),
            }
        })
    }

    pub fn bytes(&self) -> u64 {
        self.vertices.size()
            + self.indices.size()
            + self.wires.as_ref().map_or(0, |(buffer, _)| buffer.size())
            + (self.placements.len() * size_of::<DetailPlacement>()) as u64
    }

    fn instance(&self, eye: DVec3, place: Vec4, heading: f32, scale: Vec3) -> Instance {
        let [east, north, up] = self.axes;
        let (sin, cos) = heading.sin_cos();
        Instance {
            offset: (self.center - eye).as_vec3(),
            east,
            north,
            up,
            place,
            turn: Vec4::new(sin, cos, scale.x, scale.y),
        }
    }

    fn distance(&self, eye: DVec3, placement: &DetailPlacement) -> f64 {
        let [east, north, up] = self.axes.map(|axis| axis.as_dvec3());
        let [x, y, z] = placement.position.map(f64::from);
        let position = self.center + east * x + north * y + up * (z + f64::from(placement.ground));
        position.distance(eye)
    }
}

impl CityDetailsLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        use wgpu::util::DeviceExt;
        let vertex_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32, 2 => Snorm8x4, 3 => Unorm8x4, 4 => Float32x2
        ];
        let instance_attributes = wgpu::vertex_attr_array![
            5 => Float32x3, 6 => Float32x3, 7 => Float32x3, 8 => Float32x3,
            9 => Float32x4, 10 => Float32x4
        ];
        let pipeline = |source, surface| {
            factory.build(PipelineSpec {
                source,
                uses_tiles: false,
                buffers: &[
                    Some(vertex_layout::<DetailVertex>(&vertex_attributes)),
                    Some(instance_layout::<Instance>(&instance_attributes)),
                ],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                surface,
            })
        };
        let library = models();
        let buffer = |contents: &[u8], usage| {
            factory
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("city detail models"),
                    contents,
                    usage,
                })
        };
        Self {
            solid: pipeline(
                concat!(
                    include_str!("../shaders/city_details.wgsl"),
                    include_str!("../shaders/city_details_surface.wgsl")
                ),
                SurfaceKind::Opaque,
            ),
            pools: pipeline(
                concat!(
                    include_str!("../shaders/city_details.wgsl"),
                    include_str!("../shaders/city_details_pool.wgsl")
                ),
                SurfaceKind::Overlay,
            ),
            cables: wires::pipeline::<Instance>(factory, &instance_attributes),
            vertices: buffer(
                bytemuck::cast_slice(&library.vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                bytemuck::cast_slice(&library.indices),
                wgpu::BufferUsages::INDEX,
            ),
            ranges: library.ranges,
            shelter: library.shelter,
            light_pool: library.light_pool,
        }
    }

    fn batches(
        &self,
        eye: DVec3,
        block: &CityDetailsBlock,
        is_wanted: &dyn Fn(&DetailPlacement, f64) -> bool,
    ) -> Batches {
        let mut batches = Batches::default();
        let near: Vec<&DetailPlacement> = block
            .placements
            .iter()
            .filter(|placement| is_wanted(placement, block.distance(eye, placement)))
            .collect();
        let instance = |placement: &DetailPlacement| {
            let [x, y, z] = placement.position;
            let place = Vec4::new(x, y, z, placement.ground);
            let stretch = placement
                .kind
                .model_length_m()
                .filter(|_| placement.stretch > 0.0)
                .map_or(1.0, |length| placement.stretch / length);
            let is_round = matches!(placement.kind, PropKind::Bandstand | PropKind::IronFountain);
            let depth = if is_round { stretch } else { 1.0 };
            block.instance(
                eye,
                place,
                placement.heading,
                Vec3::new(stretch, depth, 0.0),
            )
        };
        for (kind, range) in PropKind::ALL.iter().zip(&self.ranges) {
            batches.add(
                range,
                near.iter()
                    .filter(|placement| placement.kind == *kind)
                    .map(|placement| instance(placement)),
            );
        }
        batches.add(
            &self.shelter,
            near.iter()
                .filter(|placement| placement.shelter)
                .map(|placement| instance(placement)),
        );
        batches
    }

    fn draw_batches(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass, batches: &Batches) {
        if batches.draws.is_empty() {
            return;
        }
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&batches.instances).slice(..));
        for (indices, instances) in &batches.draws {
            pass.draw_indexed(indices.clone(), 0, instances.clone());
        }
    }

    fn draw_ground(
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        block: &CityDetailsBlock,
        first: u32,
    ) {
        if block.index_count <= first {
            return;
        }
        let still = block.instance(eye, Vec4::ZERO, 0.0, Vec3::new(1.0, 1.0, 0.0));
        pass.set_vertex_buffer(0, block.vertices.slice(..));
        pass.set_index_buffer(block.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&[still]).slice(..));
        pass.draw_indexed(first..block.index_count, 0, 0..1);
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        blocks: &[&CityDetailsBlock],
    ) {
        if blocks.is_empty() {
            return;
        }
        pass.set_pipeline(&self.solid);
        for block in blocks {
            Self::draw_ground(gpu, pass, eye, block, 0);
            let batches = self.batches(eye, block, &|placement, distance| {
                distance < placement.kind.reach_m()
            });
            self.draw_batches(gpu, pass, &batches);
        }
    }

    fn draw_wires(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        block: &CityDetailsBlock,
    ) {
        let Some((buffer, count)) = &block.wires else {
            return;
        };
        if block.center.distance(eye) > WIRES_REACH_M {
            return;
        }
        let still = block.instance(eye, Vec4::ZERO, 0.0, Vec3::new(1.0, 1.0, 0.0));
        pass.set_pipeline(&self.cables);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&[still]).slice(..));
        pass.draw(0..*count, 0..1);
    }

    pub fn draw_light_pools(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        blocks: &[&CityDetailsBlock],
    ) {
        for block in blocks {
            self.draw_wires(gpu, pass, eye, block);
            let pools = block.placements.iter().filter_map(|placement| {
                let radius = placement.kind.light_pool_m() as f32;
                let is_near = radius > 0.0 && block.distance(eye, placement) < POOL_REACH_M;
                is_near.then(|| {
                    let [x, y, z] = placement.position;
                    let place = Vec4::new(x, y, z + POOL_HEIGHT_M, placement.ground);
                    block.instance(eye, place, 0.0, Vec3::new(radius, radius, 0.0))
                })
            });
            let mut batches = Batches::default();
            batches.add(&self.light_pool, pools);
            if !batches.draws.is_empty() {
                pass.set_pipeline(&self.pools);
                self.draw_batches(gpu, pass, &batches);
            }
        }
    }

    pub fn draw_casters(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        blocks: &[&CityDetailsBlock],
        reaches: impl Fn(DVec3, f64) -> bool,
    ) {
        if blocks.is_empty() {
            return;
        }
        pass.set_pipeline(&self.solid);
        for block in blocks {
            Self::draw_ground(gpu, pass, eye, block, block.upright_from);
            let batches = self.batches(eye, block, &|placement, distance| {
                let [east, north, _] = block.axes.map(|axis| axis.as_dvec3());
                let [x, y, _] = placement.position.map(f64::from);
                distance < placement.kind.reach_m()
                    && reaches(block.center + east * x + north * y, 20.0)
            });
            self.draw_batches(gpu, pass, &batches);
        }
    }
}
