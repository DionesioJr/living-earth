mod pipelines;

use std::ops::Range;
use std::sync::Arc;

use earth_core::buildings::{BuildingMesh, WallSet};
use earth_core::cells::{self, Cell};
use glam::{DVec3, Vec3};

use super::facades::{FacadeView, Facades};
use super::near_facades::NearView;
use super::{PipelineFactory, SurfaceKind};
use crate::renderer::Gpu;
use crate::stats;
use crate::visibility::hidden::{HiddenCells, new_block_id};
use crate::visibility::{Shown, Sight};
pub use pipelines::ReliefPipelines;
use pipelines::{BlockInstance, NearInstance};

const CELL_MARGIN_M: f32 = 2.0;
const NEAR_IDS: u64 = 1 << 63;
const FADE_FROM: f64 = 0.93;
const WALL_DEPTH_M: f64 = 3.0;
const DEPTH_FIRST_WITHIN_M: f64 = 2_500.0;

#[derive(Clone, Copy, PartialEq)]
enum Order {
    Fading,
    DepthFirst,
    Direct,
}

struct SeenBlock<'a> {
    block: &'a BuildingBlock,
    index: u32,
    order: Order,
    runs: Vec<Range<u32>>,
}

struct NearPart<'a> {
    vertices: &'a wgpu::Buffer,
    indices: &'a wgpu::Buffer,
    instance: wgpu::Buffer,
    is_solid: bool,
    unfaded_m: f64,
    shown: Vec<Shown>,
}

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
    relief: Option<ReliefPipelines>,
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
        Self {
            relief: factory
                .casts
                .then(|| ReliefPipelines::casting(factory, &facades.layout)),
            casts: factory.casts,
            pipeline: pipelines::blocks(factory, &facades.layout, false, SurfaceKind::Opaque),
            facades,
        }
    }

    pub fn facades_layout(&self) -> wgpu::BindGroupLayout {
        self.facades.layout.clone()
    }

    pub fn relieve_with(&mut self, relief: &ReliefPipelines) {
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
        let near = view.near;
        let instances: Vec<BlockInstance> = blocks
            .iter()
            .map(|block| BlockInstance {
                offset: (block.center - eye).as_vec3(),
                height_reach: block.height_reach,
                east: block.axes[0],
                north: block.axes[1],
                up: block.axes[2],
                near_reach: near
                    .filter(|near| near.mesh.blocks.contains(&block.id))
                    .map_or(0.0, |near| near.reach_m),
            })
            .collect();
        self.facades.prepare(gpu, eye, view);
        pass.set_bind_group(1, &self.facades.group, &[]);
        let parts = near.map_or_else(Vec::new, |near| {
            self.near_parts(gpu, sight, near, hidden.as_deref_mut())
        });
        let seen: Vec<SeenBlock> = (0_u32..)
            .zip(blocks)
            .map(|(index, block)| SeenBlock {
                block,
                index,
                order: if instances[index as usize].near_reach > 0.0 {
                    Order::Fading
                } else if block.center.distance(eye) < DEPTH_FIRST_WITHIN_M {
                    Order::DepthFirst
                } else {
                    Order::Direct
                },
                runs: sight.unhidden_runs(
                    (block.id, block.center, block.axes),
                    &block.cells,
                    CELL_MARGIN_M,
                    hidden.as_deref_mut(),
                ),
            })
            .filter(|seen| !seen.runs.is_empty())
            .collect();
        let instances = (!instances.is_empty()).then(|| gpu.vertex_buffer(&instances));
        let draw_blocks = |pass: &mut wgpu::RenderPass, pipeline, wanted: &[Order]| {
            let Some(instances) = &instances else {
                return;
            };
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(1, instances.slice(..));
            for seen in seen.iter().filter(|seen| wanted.contains(&seen.order)) {
                seen.draw(pass);
            }
        };
        let Some(relief) = relief else {
            draw_blocks(pass, &self.pipeline, &Order::ALL);
            return;
        };
        let Some(ordered) = &relief.ordered else {
            pass.set_pipeline(&relief.relief);
            parts.iter().for_each(|part| part.draw(pass, |_| true));
            draw_blocks(pass, &self.pipeline, &Order::ALL);
            return;
        };
        let solid =
            |shown: &Shown, part: &NearPart| part.is_solid && shown.farthest_m < part.unfaded_m;
        pass.set_pipeline(&ordered.solid_depth);
        for part in &parts {
            part.draw(pass, |shown| solid(shown, part));
        }
        draw_blocks(pass, &ordered.block_depth, &[Order::DepthFirst]);
        pass.set_pipeline(&relief.relief);
        for part in &parts {
            part.draw(pass, |shown| !solid(shown, part));
        }
        draw_blocks(pass, &ordered.fading_blocks, &[Order::Fading]);
        pass.set_pipeline(&ordered.solid_paint);
        for part in &parts {
            part.draw(pass, |shown| solid(shown, part));
        }
        draw_blocks(pass, &ordered.block_paint, &[Order::DepthFirst]);
        draw_blocks(pass, &self.pipeline, &[Order::Direct]);
    }

    fn near_parts<'a>(
        &self,
        gpu: &Gpu,
        sight: &Sight,
        near: NearView<'a>,
        mut hidden: Option<&mut HiddenCells>,
    ) -> Vec<NearPart<'a>> {
        let mesh = near.mesh;
        let sources = [
            (&mesh.relief, near.reach_m),
            (&mesh.roofs, near.roof_reach_m),
        ];
        let mut parts = Vec::new();
        for (source, (geometry, reach)) in (0_u64..).zip(sources) {
            let Some(geometry) = geometry.as_ref().filter(|_| reach > 0.0) else {
                continue;
            };
            let instance = gpu.vertex_buffer(&[NearInstance {
                offset: (mesh.origin - sight.eye).as_vec3(),
                up: mesh.origin.normalize().as_vec3(),
                reach,
            }]);
            let lists = [
                (&geometry.solid, !self.casts),
                (&geometry.cut, !self.casts),
                (&geometry.casting, true),
            ];
            for (list, (found, is_wanted)) in (0_u64..).zip(lists) {
                let Some((indices, cells)) = found.as_ref().filter(|_| is_wanted) else {
                    continue;
                };
                let id = NEAR_IDS | (mesh.generation << 3) | (source << 2) | list;
                let place = (id, mesh.origin, mesh.axes);
                parts.push(NearPart {
                    vertices: &geometry.vertices,
                    indices,
                    instance: instance.clone(),
                    is_solid: list == 0,
                    unfaded_m: f64::from(reach) * FADE_FROM - WALL_DEPTH_M,
                    shown: sight.facing_runs(place, cells, CELL_MARGIN_M, hidden.as_deref_mut()),
                });
            }
        }
        parts
    }
}

impl Order {
    const ALL: [Self; 3] = [Self::Fading, Self::DepthFirst, Self::Direct];
}

impl SeenBlock<'_> {
    fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_vertex_buffer(0, self.block.vertices.slice(..));
        pass.set_index_buffer(self.block.indices.slice(..), wgpu::IndexFormat::Uint32);
        for run in &self.runs {
            stats::draw_indexed(pass, run.clone(), 0, self.index..self.index + 1);
        }
    }
}

impl NearPart<'_> {
    fn draw(&self, pass: &mut wgpu::RenderPass, is_wanted: impl Fn(&Shown) -> bool) {
        let mut wanted = self
            .shown
            .iter()
            .filter(|shown| is_wanted(shown))
            .flat_map(|shown| &shown.runs)
            .peekable();
        if wanted.peek().is_none() {
            return;
        }
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_vertex_buffer(1, self.instance.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for run in wanted {
            stats::draw_indexed(pass, run.clone(), 0, 0..1);
        }
    }
}
