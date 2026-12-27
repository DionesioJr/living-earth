use std::collections::BTreeMap;
use std::hash::Hash;
use std::ops::Range;
use std::sync::Arc;

use bytemuck::Zeroable;
use earth_core::geodesy::Geodetic;
use earth_core::tile::TileId;
use glam::DVec3;

use super::carpet::CarpetTile;
use super::meadow::PlantChunk;
use super::scatter::PlantInstance;
use super::species::{PLANTS, Plant};
use super::{Anchor, GroundPlantsLayer, Settings};
use crate::camera::Pose;
use crate::layers::vegetation::is_in_view;
use crate::layers::vegetation::steady::Steady;
use crate::renderer::Gpu;

const CASTING_GROUPS: [u8; 3] = [0, 3, 6];
const CASTER_DETAIL: usize = 1;
const SHARE_MARGIN: f64 = 1.12;
const PER_PLANT_WITHIN_M: f64 = 48.0;
const KEPT_WITHIN_M: f64 = 0.2;
const CULLED_RADIUS_M: f64 = 2.6;

#[derive(Clone, Copy)]
pub struct PlantView<'a> {
    pub chunks: &'a [Arc<PlantChunk>],
    pub carpets: &'a [Arc<CarpetTile>],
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
    steady: Option<Steady>,
    anchors: Vec<TileId>,
    buckets: Vec<Bucket>,
    instances: Option<wgpu::Buffer>,
}

pub fn distance_scale(reach: f64) -> f64 {
    reach.clamp(0.6, 1.25)
}

pub(super) fn anchor_of(tile: TileId, eye: DVec3) -> Anchor {
    let bounds = tile.bounds();
    let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
    Anchor {
        offset: (frame.origin - eye).as_vec3(),
        east: frame.east.as_vec3(),
        north: frame.north.as_vec3(),
        up: frame.up.as_vec3(),
    }
}

type Gathered = BTreeMap<(usize, usize, usize, usize), Vec<PlantInstance>>;

struct Viewpoint<'a> {
    pose: &'a Pose,
    aspect: f32,
    exaggeration: f32,
    scale: f64,
    density: f64,
    steady: Steady,
}

impl Viewpoint<'_> {
    fn sort_singly(
        &self,
        gathered: &mut Gathered,
        anchor: (usize, &Anchor),
        plant: Plant,
        variant: usize,
        instances: &[PlantInstance],
    ) {
        let (slot, frame) = anchor;
        let reach = plant.reach();
        for instance in instances {
            let [x, y, z, height] = instance.place;
            let position = (frame.offset
                + frame.east * x
                + frame.north * y
                + frame.up * (z + height * self.exaggeration))
                .as_dvec3();
            let distance = position.length() / self.scale;
            let share = reach.kept(distance) * self.density * SHARE_MARGIN;
            if f64::from(instance.traits[2]) > share * 255.0
                || !is_in_view(
                    self.pose,
                    self.aspect,
                    position,
                    self.steady.widened(position, CULLED_RADIUS_M),
                )
            {
                continue;
            }
            gathered
                .entry((slot, plant as usize, variant, reach.detail(distance)))
                .or_default()
                .push(*instance);
        }
    }
}

impl GroundPlantsLayer {
    fn gather(
        &self,
        gpu: &Gpu,
        seen: (&Pose, f32, f32),
        steady: Steady,
        view: &PlantView,
    ) -> Shown {
        let (pose, aspect, exaggeration) = seen;
        let point = Viewpoint {
            pose,
            aspect,
            exaggeration,
            scale: distance_scale(view.reach),
            density: view.density,
            steady,
        };
        let mut anchors: Vec<TileId> = Vec::new();
        let mut frames: Vec<Anchor> = Vec::new();
        let mut gathered = Gathered::new();
        for plants in view.chunks {
            let chunk = &plants.chunk;
            let offset = chunk.center - pose.eye;
            let radius = steady.widened(offset, chunk.radius_m);
            if !is_in_view(pose, aspect, offset, radius) {
                continue;
            }
            let distance = (offset.length() - chunk.radius_m).max(0.0) / point.scale;
            let anchor = anchors
                .iter()
                .position(|tile| *tile == plants.anchor)
                .unwrap_or_else(|| {
                    anchors.push(plants.anchor);
                    frames.push(anchor_of(plants.anchor, pose.eye));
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
                if count == 0 {
                    continue;
                }
                let found = &batch.instances[..count];
                if distance < PER_PLANT_WITHIN_M {
                    let placed = (anchor, &frames[anchor]);
                    point.sort_singly(&mut gathered, placed, batch.plant, batch.variant, found);
                } else {
                    let key = (
                        anchor,
                        batch.plant as usize,
                        batch.variant,
                        reach.detail(distance),
                    );
                    gathered.entry(key).or_default().extend_from_slice(found);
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
            steady: Some(steady),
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
        (aspect, mip_bias, exaggeration): (f32, f32, f32),
        view: &PlantView,
    ) {
        self.write_settings(gpu, mip_bias, view);
        let steady = Steady::new(pose, KEPT_WITHIN_M, |hasher| {
            [aspect, exaggeration].map(f32::to_bits).hash(hasher);
            [view.reach, view.density].map(f64::to_bits).hash(hasher);
            for chunk in view.chunks {
                Arc::as_ptr(chunk).hash(hasher);
            }
        });
        let serves = |shown: &Shown| shown.steady.is_some_and(|kept| kept.still_serves(&steady));
        if !serves(&self.shown.borrow()) {
            let shown = self.gather(gpu, (pose, aspect, exaggeration), steady, view);
            self.shown.replace(shown);
        }
        pass.set_pipeline(&self.pipeline);
        self.issue(gpu, pass, pose.eye, &self.shown.borrow(), |bucket| {
            Some(bucket.detail)
        });
        pass.set_bind_group(1, &self.materials, &[]);
        self.carpet.draw(
            gpu,
            pass,
            (pose, aspect),
            view,
            &mut self.carpet_cache.borrow_mut(),
        );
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
