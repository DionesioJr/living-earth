use std::ops::Range;

use earth_core::cells::{Cell, runs};
use glam::{DVec3, Vec3};

use crate::camera::{Pose, VERTICAL_FOV};
use crate::layers::shadows::Cascade;

pub const TURN_MARGIN_DEG: f64 = 30.0;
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

    pub fn shows_cell(&self, origin: DVec3, axes: [Vec3; 3], cell: &Cell, margin_m: f32) -> bool {
        let lifted = |height: f32| [height, height * self.exaggeration];
        let [low, low_lifted] = lifted(cell.low.z);
        let [high, high_lifted] = lifted(cell.high.z);
        let low = cell.low.with_z(low.min(low_lifted)) - Vec3::splat(margin_m);
        let high = cell.high.with_z(high.max(high_lifted)) + Vec3::splat(margin_m);
        let axes = axes.map(|axis| axis.normalize().as_dvec3());
        let middle = ((low + high) / 2.0).as_dvec3();
        let half = ((high - low) / 2.0).as_dvec3();
        let center = origin + axes[0] * middle.x + axes[1] * middle.y + axes[2] * middle.z;
        self.shows_box(
            center,
            [axes[0] * half.x, axes[1] * half.y, axes[2] * half.z],
        )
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
