mod lamps;
mod wires;

use bytemuck::{Pod, Zeroable};
use earth_core::cells::{self, Cell};
use earth_core::city_details::{DetailMesh, DetailPlacement, DetailVertex, PropKind, models};
use glam::{DVec3, Vec3, Vec4};

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;
use crate::stats;
use crate::visibility::Sight;
use crate::visibility::hidden::{HiddenCells, new_block_id};

const POOL_REACH_M: f64 = 380.0;
const POOL_HEIGHT_M: f32 = 0.28;
const WIRES_REACH_M: f64 = 1_300.0;
const CELL_MARGIN_M: f32 = 3.0;
const PROP_RADIUS_M: f64 = 30.0;
const FAR_SHAPE_FROM_M: f64 = 90.0;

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
    id: u64,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    cells: Vec<Cell>,
    upright_from: u32,
    center: DVec3,
    axes: [Vec3; 3],
    placements: Vec<DetailPlacement>,
    wires: Option<(wgpu::Buffer, u32)>,
}

pub struct CityDetailsLayer {
    ground: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    pools: wgpu::RenderPipeline,
    cables: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    ranges: Vec<std::ops::Range<u32>>,
    far: Vec<std::ops::Range<u32>>,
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
    pub fn upload(gpu: &Gpu, mut mesh: DetailMesh) -> Option<Self> {
        let vertices = &mesh.vertices;
        let place = |index: u32| {
            let vertex = &vertices[index as usize];
            Vec3::from(vertex.position) + Vec3::Z * vertex.ground
        };
        let (floors, upright) = mesh.indices.split_at_mut(mesh.upright_from as usize);
        let mut cells = cells::group(floors, 0, [Vec3::X, Vec3::Y], place);
        cells.extend(cells::group(
            upright,
            mesh.upright_from,
            [Vec3::X, Vec3::Y],
            place,
        ));
        let is_empty =
            mesh.indices.is_empty() && mesh.placements.is_empty() && mesh.wires.is_empty();
        (!is_empty).then(|| {
            let placeholder = [DetailVertex::zeroed()];
            let has_mesh = !mesh.indices.is_empty();
            Self {
                id: new_block_id(),
                vertices: gpu.vertex_buffer(if has_mesh {
                    &mesh.vertices
                } else {
                    &placeholder
                }),
                indices: gpu.index_buffer(if has_mesh { &mesh.indices } else { &[0] }),
                cells,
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

    fn position(&self, placement: &DetailPlacement) -> DVec3 {
        let [east, north, up] = self.axes.map(|axis| axis.as_dvec3());
        let [x, y, z] = placement.position.map(f64::from);
        self.center + east * x + north * y + up * (z + f64::from(placement.ground))
    }

    fn distance(&self, eye: DVec3, placement: &DetailPlacement) -> f64 {
        self.position(placement).distance(eye)
    }
}

macro_rules! surface_source {
    ($grime:literal) => {
        concat!(
            $grime,
            include_str!("../shaders/city_details.wgsl"),
            include_str!("../shaders/city_details_surface.wgsl"),
            include_str!("../shaders/city_details_granite.wgsl"),
            include_str!("../shaders/city_details_facade.wgsl")
        )
    };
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
            ground: pipeline(
                surface_source!("const SHOWS_GRIME: bool = false;\n"),
                SurfaceKind::Opaque,
            ),
            solid: pipeline(
                surface_source!("const SHOWS_GRIME: bool = true;\n"),
                SurfaceKind::Opaque,
            ),
            pools: pipeline(
                concat!(
                    include_str!("../shaders/city_details.wgsl"),
                    include_str!("../shaders/city_details_pool.wgsl")
                ),
                SurfaceKind::Glow,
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
            far: library.far,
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
        for ((kind, range), far) in PropKind::ALL.iter().zip(&self.ranges).zip(&self.far) {
            let of_kind = |is_far: bool| {
                near.iter()
                    .filter(move |placement| {
                        placement.kind == *kind
                            && (range == far
                                || (block.distance(eye, placement) >= FAR_SHAPE_FROM_M) == is_far)
                    })
                    .map(|placement| instance(placement))
            };
            batches.add(range, of_kind(false));
            if far != range {
                batches.add(far, of_kind(true));
            }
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
            stats::draw_indexed(pass, indices.clone(), 0, instances.clone());
        }
    }

    fn draw_ground(
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        sight: &Sight,
        block: &CityDetailsBlock,
        first: u32,
        hidden: Option<&mut HiddenCells>,
    ) {
        let start = block.cells.partition_point(|cell| cell.first < first);
        let place = (block.id, block.center, block.axes);
        let runs = sight.unhidden_runs(place, &block.cells[start..], CELL_MARGIN_M, hidden);
        if runs.is_empty() {
            return;
        }
        let still = block.instance(sight.eye, Vec4::ZERO, 0.0, Vec3::new(1.0, 1.0, 0.0));
        pass.set_vertex_buffer(0, block.vertices.slice(..));
        pass.set_index_buffer(block.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&[still]).slice(..));
        for run in runs {
            stats::draw_indexed(pass, run, 0, 0..1);
        }
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        sight: &Sight,
        blocks: &[&CityDetailsBlock],
        hidden: &mut HiddenCells,
    ) {
        if blocks.is_empty() {
            return;
        }
        pass.set_pipeline(&self.solid);
        for block in blocks {
            let batches = self.batches(sight.eye, block, &|placement, distance| {
                distance < placement.kind.reach_m()
                    && sight.shows_sphere(block.position(placement), PROP_RADIUS_M)
            });
            self.draw_batches(gpu, pass, &batches);
        }
        pass.set_pipeline(&self.ground);
        for block in blocks {
            Self::draw_ground(gpu, pass, sight, block, 0, Some(&mut *hidden));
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
        sight: &Sight,
        blocks: &[&CityDetailsBlock],
    ) {
        let eye = sight.eye;
        for block in blocks {
            self.draw_wires(gpu, pass, eye, block);
            let pools = block.placements.iter().filter_map(|placement| {
                let radius = placement.kind.light_pool_m() as f32;
                let is_near = radius > 0.0
                    && block.distance(eye, placement) < POOL_REACH_M
                    && sight.shows_sphere(block.position(placement), PROP_RADIUS_M);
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
                self.draw_batches(gpu, pass, &batches);
            }
        }
    }

    pub fn draw_casters(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        sight: &Sight,
        blocks: &[&CityDetailsBlock],
    ) {
        if blocks.is_empty() {
            return;
        }
        pass.set_pipeline(&self.solid);
        for block in blocks {
            Self::draw_ground(gpu, pass, sight, block, block.upright_from, None);
            let batches = self.batches(sight.eye, block, &|placement, distance| {
                distance < placement.kind.reach_m()
                    && sight.shows_sphere(block.position(placement), PROP_RADIUS_M)
            });
            self.draw_batches(gpu, pass, &batches);
        }
    }
}
