use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use bytemuck::Zeroable;
use earth_core::geodesy::Geodetic;
use earth_core::tile::TileId;
use glam::DVec3;

use super::meadow::PlantChunk;
use super::scatter::PlantInstance;
use super::species::{PLANTS, Plant};
use super::{Anchor, GroundPlantsLayer, Settings};
use crate::camera::Pose;
use crate::layers::vegetation::is_in_view;
use crate::renderer::Gpu;

const CASTING_GROUPS: [u8; 3] = [0, 3, 6];
const CASTER_DETAIL: usize = 1;
const SHARE_MARGIN: f64 = 1.12;

#[derive(Clone, Copy)]
pub struct PlantView<'a> {
    pub chunks: &'a [Arc<PlantChunk>],
    pub reach: f64,
    pub density: f64,
}

struct Bucket {
    anchor: usize,
    plant: Plant,
    variant: usize,
    detail: usize,
    instances: Range<u32>,
}

#[derive(Default)]
pub struct Shown {
    anchors: Vec<TileId>,
    buckets: Vec<Bucket>,
    instances: Option<wgpu::Buffer>,
}

pub fn distance_scale(reach: f64) -> f64 {
    reach.clamp(0.6, 1.25)
}

fn anchor_of(tile: TileId, eye: DVec3) -> Anchor {
    let bounds = tile.bounds();
    let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
    Anchor {
        offset: (frame.origin - eye).as_vec3(),
        east: frame.east.as_vec3(),
        north: frame.north.as_vec3(),
        up: frame.up.as_vec3(),
    }
}

impl GroundPlantsLayer {
    fn gather(&self, gpu: &Gpu, pose: &Pose, aspect: f32, view: &PlantView) -> Shown {
        let scale = distance_scale(view.reach);
        let mut anchors: Vec<TileId> = Vec::new();
        let mut gathered: BTreeMap<(usize, usize, usize, usize), Vec<PlantInstance>> =
            BTreeMap::new();
        for plants in view.chunks {
            let chunk = &plants.chunk;
            let offset = chunk.center - pose.eye;
            if !is_in_view(pose, aspect, offset, chunk.radius_m) {
                continue;
            }
            let distance = (offset.length() - chunk.radius_m).max(0.0) / scale;
            let anchor = anchors
                .iter()
                .position(|tile| *tile == plants.anchor)
                .unwrap_or_else(|| {
                    anchors.push(plants.anchor);
                    anchors.len() - 1
                });
            for batch in &chunk.batches {
                let reach = batch.plant.reach();
                let share = reach.kept(distance) * view.density * SHARE_MARGIN;
                if share <= 0.0 {
                    continue;
                }
                let limit = share * 255.0;
                let count = batch
                    .instances
                    .partition_point(|instance| f64::from(instance.traits[2]) <= limit);
                if count > 0 {
                    let key = (
                        anchor,
                        batch.plant as usize,
                        batch.variant,
                        reach.detail(distance),
                    );
                    gathered
                        .entry(key)
                        .or_default()
                        .extend_from_slice(&batch.instances[..count]);
                }
            }
        }
        let mut instances = Vec::new();
        let buckets = gathered
            .into_iter()
            .map(|((anchor, plant, variant, detail), found)| {
                let first = instances.len() as u32;
                instances.extend(found);
                Bucket {
                    anchor,
                    plant: PLANTS[plant],
                    variant,
                    detail,
                    instances: first..instances.len() as u32,
                }
            })
            .collect();
        Shown {
            anchors,
            buckets,
            instances: (!instances.is_empty()).then(|| gpu.vertex_buffer(&instances)),
        }
    }

    fn issue(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        eye: DVec3,
        shown: &Shown,
        detail_of: impl Fn(&Bucket) -> Option<usize>,
    ) {
        let Some(instances) = &shown.instances else {
            return;
        };
        let anchors: Vec<Anchor> = shown
            .anchors
            .iter()
            .map(|tile| anchor_of(*tile, eye))
            .collect();
        let anchors = gpu.vertex_buffer(&anchors);
        let stride = size_of::<Anchor>() as u64;
        pass.set_bind_group(1, &self.materials, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_vertex_buffer(1, instances.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for bucket in &shown.buckets {
            let Some(detail) = detail_of(bucket) else {
                continue;
            };
            let [first, count] =
                self.kinds[bucket.plant as usize].variants[bucket.variant].lods[detail];
            let at = bucket.anchor as u64 * stride;
            pass.set_vertex_buffer(2, anchors.slice(at..at + stride));
            pass.draw_indexed(first..first + count, 0, bucket.instances.clone());
        }
    }

    fn write_settings(&self, gpu: &Gpu, mip_bias: f32, view: &PlantView) {
        let settings = Settings {
            mip_bias,
            distance_scale: distance_scale(view.reach) as f32,
            density: view.density as f32,
            ..Settings::zeroed()
        };
        gpu.queue
            .write_buffer(&self.settings, 0, bytemuck::bytes_of(&settings));
    }

    pub fn draw(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass,
        pose: &Pose,
        (aspect, mip_bias): (f32, f32),
        view: &PlantView,
    ) {
        self.write_settings(gpu, mip_bias, view);
        let shown = self.gather(gpu, pose, aspect, view);
        pass.set_pipeline(&self.pipeline);
        self.issue(gpu, pass, pose.eye, &shown, |bucket| Some(bucket.detail));
        self.shown.replace(shown);
    }

    pub fn draw_casters(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass, eye: DVec3) {
        let shown = self.shown.borrow();
        pass.set_pipeline(&self.casters);
        self.issue(gpu, pass, eye, &shown, |bucket| {
            let group = bucket.plant.group();
            let casts = CASTING_GROUPS.contains(&group) && (group != 0 || bucket.detail == 0);
            casts.then(|| bucket.detail.max(CASTER_DETAIL))
        });
    }
}
