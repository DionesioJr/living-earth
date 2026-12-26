use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use earth_core::tile::TileId;
use glam::DVec3;

use super::carpet::{BushInstance, CarpetCell, CarpetTile};
use super::draw::{PlantView, anchor_of, distance_scale};
use super::species::CARPET_END_M;
use super::{Anchor, PipelineFactory, PipelineSpec, SurfaceKind, instance_layout};
use crate::camera::Pose;
use crate::layers::vegetation::is_in_view;
use crate::renderer::Gpu;

const LIGHT: &str = include_str!("../../shaders/vegetation_light.wgsl");
const CARPET: &str = include_str!("../../shaders/ground_carpet.wgsl");
const BUSH: &str = include_str!("../../shaders/ground_bush.wgsl");
const CLUMPS_END_M: f64 = 420.0;
const BUSHES_START_M: f64 = 80.0;
const MAT_VERTICES: std::ops::Range<u32> = 0..6;
const CLUMP_VERTICES: std::ops::Range<u32> = 6..12;

struct Uploaded {
    cells: Option<wgpu::Buffer>,
    bushes: Option<wgpu::Buffer>,
}

#[derive(Default)]
pub struct CarpetCache {
    tiles: HashMap<TileId, Uploaded>,
}

pub struct CarpetPipelines {
    ground: wgpu::RenderPipeline,
    bushes: wgpu::RenderPipeline,
}

struct Placed<'a> {
    tile: &'a Arc<CarpetTile>,
    anchor: u64,
    nearest: f64,
}

impl CarpetPipelines {
    pub fn new(factory: &PipelineFactory, layout: &wgpu::BindGroupLayout) -> Self {
        let cell = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x2, 3 => Unorm8x4, 4 => Unorm8x4,
            5 => Unorm8x4
        ];
        let bush = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Unorm8x4, 2 => Float32x2, 3 => Unorm8x4
        ];
        let anchor = wgpu::vertex_attr_array![
            7 => Float32x3, 8 => Float32x3, 9 => Float32x3, 10 => Float32x3
        ];
        let anchor = wgpu::VertexBufferLayout {
            array_stride: 0,
            ..instance_layout::<Anchor>(&anchor)
        };
        let build = |shader: &str, instances: wgpu::VertexBufferLayout| {
            factory.build_with(
                PipelineSpec {
                    source: &[LIGHT, shader].join("\n"),
                    uses_tiles: false,
                    buffers: &[Some(instances), Some(anchor.clone())],
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    surface: SurfaceKind::Cutout,
                },
                layout,
            )
        };
        Self {
            ground: build(CARPET, instance_layout::<CarpetCell>(&cell)),
            bushes: build(BUSH, instance_layout::<BushInstance>(&bush)),
        }
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        (pose, aspect): (&Pose, f32),
        view: &PlantView,
        cache: &mut CarpetCache,
    ) {
        let kept: HashSet<TileId> = view.carpets.iter().map(|tile| tile.tile).collect();
        cache.tiles.retain(|tile, _| kept.contains(tile));
        let scale = distance_scale(view.reach);
        let mut anchors: Vec<TileId> = Vec::new();
        let mut placed = Vec::new();
        for tile in view.carpets {
            let offset = tile.center - pose.eye;
            let nearest = (offset.length() - tile.radius_m).max(0.0) / scale;
            if view.density <= 0.0
                || nearest > CARPET_END_M
                || !is_in_view(pose, aspect, offset, tile.radius_m)
            {
                continue;
            }
            let anchor = anchors
                .iter()
                .position(|anchor| *anchor == tile.anchor)
                .unwrap_or_else(|| {
                    anchors.push(tile.anchor);
                    anchors.len() - 1
                });
            cache.tiles.entry(tile.tile).or_insert_with(|| Uploaded {
                cells: (!tile.cells.is_empty()).then(|| gpu.vertex_buffer(&tile.cells)),
                bushes: (!tile.bushes.is_empty()).then(|| gpu.vertex_buffer(&tile.bushes)),
            });
            placed.push(Placed {
                tile,
                anchor: anchor as u64,
                nearest,
            });
        }
        if placed.is_empty() {
            return;
        }
        placed.sort_by(|a, b| a.nearest.total_cmp(&b.nearest));
        self.issue(gpu, pass, pose.eye, &anchors, &placed, cache);
    }

    fn issue(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        anchors: &[TileId],
        placed: &[Placed],
        cache: &CarpetCache,
    ) {
        let frames: Vec<Anchor> = anchors.iter().map(|tile| anchor_of(*tile, eye)).collect();
        let frames = gpu.vertex_buffer(&frames);
        let stride = size_of::<Anchor>() as u64;
        let at = |place: &Placed| frames.slice(place.anchor * stride..(place.anchor + 1) * stride);
        pass.set_pipeline(&self.ground);
        for place in placed {
            let Some(cells) = cache.tiles[&place.tile.tile].cells.as_ref() else {
                continue;
            };
            let count = place.tile.cells.len() as u32;
            pass.set_vertex_buffer(0, cells.slice(..));
            pass.set_vertex_buffer(1, at(place));
            pass.draw(MAT_VERTICES, 0..count);
            if place.nearest < CLUMPS_END_M {
                pass.draw(CLUMP_VERTICES, 0..count);
            }
        }
        pass.set_pipeline(&self.bushes);
        for place in placed {
            let Some(bushes) = cache.tiles[&place.tile.tile].bushes.as_ref() else {
                continue;
            };
            if place.nearest + place.tile.radius_m * 2.0 < BUSHES_START_M {
                continue;
            }
            let count = place.tile.bushes.len() as u32;
            pass.set_vertex_buffer(0, bushes.slice(..));
            pass.set_vertex_buffer(1, at(place));
            pass.draw(0..6, 0..count);
        }
    }
}
