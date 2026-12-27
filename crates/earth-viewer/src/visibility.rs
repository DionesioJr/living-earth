pub mod hidden;

use std::ops::Range;

use earth_core::cells::{Cell, FacingCell, runs};
use glam::{DVec3, Vec3};

use crate::camera::{Pose, VERTICAL_FOV};
use crate::layers::shadows::Cascade;
use hidden::{HiddenCells, Volume};

pub const TURN_MARGIN_DEG: f64 = 30.0;
const GROUPED_BEYOND_M: [f64; 2] = [2_000.0, 6_000.0];
const SORTED_WITHIN_M: f64 = 2_500.0;
const WIDEST_HALF_DEG: f64 = 89.0;
const APEX_BACK_SHARE: f64 = 0.15;
const LOWEST_SUN_SINE: f64 = 0.03;
const LONGEST_SHADOW_M: f64 = 5_000.0;
const SHADOW_HEADROOM_M: f64 = 10.0;

struct Sweep {
    cascade: Cascade,
    toward_light: DVec3,
    eye_height_m: f64,
}

pub struct Shown {
    pub nearest_m: f64,
    pub farthest_m: f64,
    pub runs: Vec<Range<u32>>,
}

pub struct Sight {
    pub eye: DVec3,
    planes: [DVec3; 5],
    apex: DVec3,
    exaggeration: f32,
    sweep: Option<Sweep>,
}

pub fn frustum_normals(pose: &Pose, aspect: f64) -> [DVec3; 5] {
    widened_normals(pose, aspect, 0.0)
}

fn widened_normals(pose: &Pose, aspect: f64, margin_deg: f64) -> [DVec3; 5] {
    let widened = |half: f64| {
        (half + margin_deg.to_radians())
            .min(WIDEST_HALF_DEG.to_radians())
            .sin_cos()
    };
    let (sin_v, cos_v) = widened(VERTICAL_FOV / 2.0);
    let (sin_h, cos_h) = widened(((VERTICAL_FOV / 2.0).tan() * aspect).atan());
    [
        pose.forward * sin_h + pose.right * cos_h,
        pose.forward * sin_h - pose.right * cos_h,
        pose.forward * sin_v + pose.up * cos_v,
        pose.forward * sin_v - pose.up * cos_v,
        pose.forward,
    ]
}

impl Sight {
    pub fn view(pose: &Pose, aspect: f64, exaggeration: f64) -> Self {
        Self {
            eye: pose.eye,
            planes: frustum_normals(pose, aspect),
            apex: DVec3::ZERO,
            exaggeration: exaggeration as f32,
            sweep: None,
        }
    }

    pub fn shadow(&self, pose: &Pose, aspect: f64, cascade: Cascade, toward_light: DVec3) -> Self {
        let mut planes = widened_normals(pose, aspect, TURN_MARGIN_DEG);
        planes[4] = DVec3::ZERO;
        Self {
            eye: self.eye,
            planes,
            apex: -pose.forward * (APEX_BACK_SHARE * cascade.half_m),
            exaggeration: self.exaggeration,
            sweep: Some(Sweep {
                cascade,
                toward_light,
                eye_height_m: pose.geodetic.height_m,
            }),
        }
    }

    pub fn shows_box(&self, center: DVec3, half: [DVec3; 3]) -> bool {
        let radius = |axis: DVec3| half.iter().map(|side| side.dot(axis).abs()).sum::<f64>();
        let offset = center - self.eye;
        let from_apex = offset - self.apex;
        let Some(sweep) = &self.sweep else {
            return self
                .planes
                .iter()
                .all(|normal| normal.dot(from_apex) >= -radius(*normal));
        };
        if !sweep.cascade.covers(center, half) {
            return false;
        }
        let up = center.normalize();
        let top_m = sweep.eye_height_m + offset.dot(self.eye.normalize()) + radius(up);
        let length = ((top_m.max(0.0) + SHADOW_HEADROOM_M)
            / up.dot(sweep.toward_light).max(LOWEST_SUN_SINE))
        .min(LONGEST_SHADOW_M);
        let tip = from_apex - sweep.toward_light * length;
        self.planes
            .iter()
            .all(|normal| normal.dot(from_apex).max(normal.dot(tip)) >= -radius(*normal))
    }

    pub fn shows_sphere(&self, center: DVec3, radius_m: f64) -> bool {
        self.shows_box(
            center,
            [
                DVec3::X * radius_m,
                DVec3::Y * radius_m,
                DVec3::Z * radius_m,
            ],
        )
    }

    fn volume(&self, origin: DVec3, axes: [Vec3; 3], cell: &Cell, margin_m: f32) -> Volume {
        let lifted = |height: f32| [height, height * self.exaggeration];
        let [low, low_lifted] = lifted(cell.low.z);
        let [high, high_lifted] = lifted(cell.high.z);
        let low = cell.low.with_z(low.min(low_lifted)) - Vec3::splat(margin_m);
        let high = cell.high.with_z(high.max(high_lifted)) + Vec3::splat(margin_m);
        let axes = axes.map(|axis| axis.normalize().as_dvec3());
        let middle = ((low + high) / 2.0).as_dvec3();
        let half = ((high - low) / 2.0).as_dvec3();
        Volume {
            center: origin + axes[0] * middle.x + axes[1] * middle.y + axes[2] * middle.z,
            half: [axes[0] * half.x, axes[1] * half.y, axes[2] * half.z],
        }
    }

    pub fn shows_cell(&self, origin: DVec3, axes: [Vec3; 3], cell: &Cell, margin_m: f32) -> bool {
        let volume = self.volume(origin, axes, cell, margin_m);
        self.shows_box(volume.center, volume.half)
    }

    pub fn unhidden_runs(
        &self,
        (id, origin, axes): (u64, DVec3, [Vec3; 3]),
        cells: &[Cell],
        margin_m: f32,
        hidden: Option<&mut HiddenCells>,
    ) -> Vec<Range<u32>> {
        let Some(hidden) = hidden else {
            return self.runs(origin, axes, cells, margin_m);
        };
        let distance = origin.distance(self.eye);
        let together = GROUPED_BEYOND_M
            .iter()
            .filter(|beyond| distance > **beyond)
            .fold(1, |together, _| together * 4);
        let mut shown = Vec::with_capacity(cells.len());
        for (index, group) in (0_u32..).zip(cells.chunks(together)) {
            let whole = Cell {
                low: group
                    .iter()
                    .fold(Vec3::INFINITY, |low, cell| low.min(cell.low)),
                high: group
                    .iter()
                    .fold(Vec3::NEG_INFINITY, |high, cell| high.max(cell.high)),
                ..group[0]
            };
            let volume = self.volume(origin, axes, &whole, margin_m);
            let is_seen = self.shows_box(volume.center, volume.half)
                && !hidden.hides((id, together as u32, index), volume);
            shown.extend(
                group
                    .iter()
                    .filter(|cell| is_seen && self.shows_cell(origin, axes, cell, margin_m)),
            );
        }
        if distance > SORTED_WITHIN_M {
            return runs(&shown, |cell| cell.count);
        }
        let mut nearest_first: Vec<(f64, Range<u32>)> = shown
            .iter()
            .map(|cell| {
                let volume = self.volume(origin, axes, cell, margin_m);
                (self.gap(&volume), cell.first..cell.first + cell.count)
            })
            .collect();
        nearest_first.sort_by(|a, b| a.0.total_cmp(&b.0));
        nearest_first.into_iter().map(|(_, run)| run).collect()
    }

    pub fn facing_runs(
        &self,
        (id, origin, axes): (u64, DVec3, [Vec3; 3]),
        cells: &[FacingCell],
        margin_m: f32,
        mut hidden: Option<&mut HiddenCells>,
    ) -> Vec<Shown> {
        let is_shadow = self.sweep.is_some();
        let offset = self.eye - origin;
        let eye = Vec3::from(axes.map(|axis| offset.dot(axis.as_dvec3()) as f32));
        let mut nearest_first = Vec::new();
        for (index, facing) in (0_u32..).zip(cells) {
            let volume = self.volume(origin, axes, &facing.cell, margin_m);
            if !self.shows_box(volume.center, volume.half)
                || hidden
                    .as_deref_mut()
                    .is_some_and(|hidden| hidden.hides((id, 1, index), volume))
            {
                continue;
            }
            let runs = if is_shadow {
                facing.whole()
            } else {
                facing.runs_toward(eye)
            };
            nearest_first.push(Shown {
                nearest_m: self.gap(&volume),
                farthest_m: self.gap(&volume) + 2.0 * volume.reach(),
                runs,
            });
        }
        nearest_first.sort_by(|a, b| a.nearest_m.total_cmp(&b.nearest_m));
        nearest_first
    }

    fn gap(&self, volume: &Volume) -> f64 {
        volume.center.distance(self.eye) - volume.reach()
    }

    pub fn runs(
        &self,
        origin: DVec3,
        axes: [Vec3; 3],
        cells: &[Cell],
        margin_m: f32,
    ) -> Vec<Range<u32>> {
        runs(cells, |cell| {
            if self.shows_cell(origin, axes, cell, margin_m) {
                cell.count
            } else {
                0
            }
        })
    }
}

#[cfg(test)]
mod tests;
