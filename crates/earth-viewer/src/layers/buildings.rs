use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use earth_core::buildings::{BuildingMesh, BuildingVertex, ReliefVertex, WallSet};
use earth_core::cells::{self, Cell};
use glam::{DVec3, Vec3};

use super::facades::{FacadeView, Facades};
use super::near_facades::NearView;
use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;
use crate::stats;
use crate::visibility::Sight;
use crate::visibility::hidden::{HiddenCells, new_block_id};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlockInstance {
    offset: Vec3,
    height_reach: f32,
    east: Vec3,
    north: Vec3,
    up: Vec3,
    near_reach: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct NearInstance {
    offset: Vec3,
    up: Vec3,
    reach: f32,
}

const CELL_MARGIN_M: f32 = 2.0;
const NEAR_IDS: u64 = 1 << 63;

pub struct BuildingBlock {
    pub id: u64,
    pub walls: Option<Arc<WallSet>>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    cells: Vec<Cell>,
    center: DVec3,
    axes: [Vec3; 3],
    height_reach: f32,
}

pub struct BuildingLayer {
    pipeline: wgpu::RenderPipeline,
    relief: Option<wgpu::RenderPipeline>,
    casts: bool,
    facades: Facades,
}

impl BuildingBlock {
    pub fn upload(gpu: &Gpu, mesh: &BuildingMesh) -> Option<Self> {
        let [east, north, up] = mesh.axes;
        let mut indices = mesh.indices.clone();
        let reach = mesh.reach.as_vec3();
        let cells = cells::group(&mut indices, 0, [Vec3::X, Vec3::Y], |index| {
            let position = mesh.vertices[index as usize].position;
            Vec3::from(position.map(|value| f32::from(value) / f32::from(i16::MAX))) * reach
        });
        (!indices.is_empty()).then(|| Self {
            id: new_block_id(),
            walls: None,
            vertices: gpu.vertex_buffer(&mesh.vertices),
            indices: gpu.index_buffer(&indices),
            index_count: indices.len() as u32,
            cells,
            center: mesh.center,
            axes: [east * mesh.reach.x, north * mesh.reach.y, up].map(|axis| axis.as_vec3()),
            height_reach: mesh.reach.z as f32,
        })
    }

    pub fn bytes(&self) -> u64 {
        let walls = self.walls.as_ref().map_or(0, |walls| walls.bytes());
        self.vertices.size() + self.indices.size() + walls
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
            2 => Float32x3, 3 => Float32, 4 => Float32x3, 5 => Float32x3, 6 => Float32x3,
            9 => Float32
        ];
        macro_rules! painted {
            ($glass:literal) => {
                concat!(
                    include_str!("../shaders/facades.wgsl"),
                    include_str!("../shaders/facade_dressing.wgsl"),
                    include_str!("../shaders/facades_historic.wgsl"),
                    include_str!("../shaders/facades_house.wgsl"),
                    include_str!("../shaders/yard_surfaces.wgsl"),
                    include_str!("../shaders/facade_surface.wgsl"),
                    include_str!($glass),
                    include_str!("../shaders/buildings.wgsl")
                )
            };
        }
        let painted_source = if factory.casts {
            painted!("../shaders/facade_glass_shadow.wgsl")
        } else {
            painted!("../shaders/facade_glass.wgsl")
        };
        let pipeline = factory.build_with(
            PipelineSpec {
                source: painted_source,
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
        );
        Self {
            relief: factory
                .casts
                .then(|| Self::relief(factory, &facades.layout)),
            casts: factory.casts,
            pipeline,
            facades,
        }
    }

    pub fn relief(
        factory: &PipelineFactory,
        facades: &wgpu::BindGroupLayout,
    ) -> wgpu::RenderPipeline {
        let near_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Snorm8x4, 2 => Snorm8x4, 3 => Float32x2, 4 => Float32,
            5 => Float32x4, 6 => Uint32x4, 7 => Unorm8x4, 8 => Unorm8x4
        ];
        let near_instance =
            wgpu::vertex_attr_array![9 => Float32x3, 10 => Float32x3, 11 => Float32];
        let near_source = if factory.casts {
            include_str!("../shaders/facade_relief_shadow.wgsl")
        } else {
            concat!(
                include_str!("../shaders/facades.wgsl"),
                include_str!("../shaders/facade_dressing.wgsl"),
                include_str!("../shaders/facades_historic.wgsl"),
                include_str!("../shaders/facades_house.wgsl"),
                include_str!("../shaders/yard_surfaces.wgsl"),
                include_str!("../shaders/facade_surface.wgsl"),
                include_str!("../shaders/facade_glass.wgsl"),
                include_str!("../shaders/facade_details.wgsl"),
                include_str!("../shaders/facade_relief.wgsl")
            )
        };
        factory.build_with(
            PipelineSpec {
                source: near_source,
                uses_tiles: false,
                buffers: &[
                    Some(vertex_layout::<ReliefVertex>(&near_attributes)),
                    Some(instance_layout::<NearInstance>(&near_instance)),
                ],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                surface: if factory.casts {
                    SurfaceKind::Opaque
                } else {
                    SurfaceKind::Cutout
                },
            },
            facades,
        )
    }

    pub fn facades_layout(&self) -> wgpu::BindGroupLayout {
        self.facades.layout.clone()
    }

    pub fn relieve_with(&mut self, relief: &wgpu::RenderPipeline) {
        self.relief.get_or_insert_with(|| relief.clone());
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        sight: &Sight,
        blocks: &[&BuildingBlock],
        view: FacadeView<'_>,
        mut hidden: Option<&mut HiddenCells>,
    ) {
        let relief = self.relief.as_ref();
        let view = FacadeView {
            near: view.near.filter(|_| relief.is_some()),
            ..view
        };
        if blocks.is_empty() && view.near.is_none() {
            return;
        }
        let eye = sight.eye;
        let instances: Vec<BlockInstance> = blocks
            .iter()
            .map(|block| BlockInstance {
                offset: (block.center - eye).as_vec3(),
                height_reach: block.height_reach,
                east: block.axes[0],
                north: block.axes[1],
                up: block.axes[2],
                near_reach: view
                    .near
                    .filter(|near| near.mesh.blocks.contains(&block.id))
                    .map_or(0.0, |near| near.reach_m),
            })
            .collect();
        let near = view.near;
        self.facades.prepare(gpu, eye, view);
        pass.set_bind_group(1, &self.facades.group, &[]);
        if let (Some(near), Some(relief)) = (near, relief) {
            pass.set_pipeline(relief);
            self.draw_near(gpu, pass, sight, near, hidden.as_deref_mut());
        }
        if blocks.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &self.facades.group, &[]);
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&instances).slice(..));
        for (index, block) in (0_u32..).zip(blocks) {
            let runs = sight.unhidden_runs(
                (block.id, block.center, block.axes),
                &block.cells,
                CELL_MARGIN_M,
                hidden.as_deref_mut(),
            );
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

    fn draw_near(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        sight: &Sight,
        near: NearView<'_>,
        mut hidden: Option<&mut HiddenCells>,
    ) {
        let parts = [
            (&near.mesh.relief, near.reach_m),
            (&near.mesh.roofs, near.roof_reach_m),
        ];
        for (part, (geometry, reach)) in (0_u64..).zip(parts) {
            let Some(geometry) = geometry.as_ref().filter(|_| reach > 0.0) else {
                continue;
            };
            let instance = NearInstance {
                offset: (near.mesh.origin - sight.eye).as_vec3(),
                up: near.mesh.origin.normalize().as_vec3(),
                reach,
            };
            pass.set_vertex_buffer(0, geometry.vertices.slice(..));
            pass.set_vertex_buffer(1, gpu.vertex_buffer(&[instance]).slice(..));
            let inner = geometry.indices.as_ref().filter(|_| !self.casts);
            for (half, (indices, cells)) in
                (0_u64..).zip(inner.into_iter().chain(&geometry.casting))
            {
                let id = NEAR_IDS | (near.mesh.generation << 2) | (part << 1) | half;
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                let axes = [Vec3::X, Vec3::Y, Vec3::Z];
                let place = (id, near.mesh.origin, axes);
                let hidden = hidden.as_deref_mut();
                for run in sight.unhidden_runs(place, cells, CELL_MARGIN_M, hidden) {
                    stats::draw_indexed(pass, run, 0, 0..1);
                }
            }
        }
    }
}
