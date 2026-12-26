use glam::{DVec2, DVec3};

use super::geometry::{closest_on_polygon, closest_on_triangle, height_on, is_cap};
use super::sheet::Layer;
use super::world::World;

pub(super) const SKIN_M: f64 = 1.0e-3;
const FARTHEST_STEP_M: f64 = 8.0;
const MOST_STEPS: usize = 4_000;
const PUSHES: usize = 8;
const UNDER_ROOF_M: f64 = 1.0e-3;
pub(super) const ELBOW_ROOM_M: f64 = 1.5;
const OPEN_ALONG_M: f64 = 30.0;

impl World {
    pub fn nearest(&self, point: DVec3, reach: f64) -> Option<(f64, DVec3)> {
        let mut best: Option<(f64, DVec3)> = None;
        self.around(point.truncate(), reach, &mut |_, corners, _, _| {
            let closest = closest_on_triangle(point, corners);
            let distance = point.distance(closest);
            if distance < best.map_or(reach, |(nearest, _)| nearest) {
                best = Some((distance, closest));
            }
        });
        best
    }

    pub fn is_inside_building(&self, at: DVec2, low: f64, high: f64) -> bool {
        let mut inside = false;
        let exaggeration = self.exaggeration;
        self.around(at, 0.0, &mut |triangle, corners, _, _| {
            if inside
                || triangle.layer != Layer::Building
                || !is_cap(corners)
                || triangle.floor(exaggeration) > high
            {
                return;
            }
            let flat = corners.map(DVec3::truncate);
            inside =
                closest_on_polygon(at, &flat) == at && height_on(corners, at) > low + UNDER_ROOF_M;
        });
        inside
    }

    pub fn is_free(&self, point: DVec3, radius: f64) -> bool {
        self.nearest(point, radius - 2.0 * SKIN_M).is_none()
            && !self.is_inside_building(point.truncate(), point.z, point.z)
    }

    fn pushed_out(&self, candidate: DVec3, before: DVec3, radius: f64) -> Option<DVec3> {
        let mut point = candidate;
        for _ in 0..PUSHES {
            let Some((distance, closest)) = self.nearest(point, radius) else {
                return Some(point);
            };
            if distance > radius - SKIN_M {
                return Some(point);
            }
            let away = (point - closest)
                .try_normalize()
                .or_else(|| (before - closest).try_normalize())?;
            point = closest + away * radius;
        }
        self.nearest(point, radius - 2.0 * SKIN_M)
            .is_none()
            .then_some(point)
    }

    pub fn slide(&self, from: DVec3, to: DVec3, radius: f64) -> DVec3 {
        if self.is_empty() || from.z.min(to.z) > self.top() + radius {
            return to;
        }
        let mut position = from;
        let mut remaining = to - from;
        let wanted = remaining.normalize_or_zero();
        for _ in 0..MOST_STEPS {
            let length = remaining.length();
            let Some(direction) = remaining.try_normalize() else {
                break;
            };
            let reach = (length + radius).min(FARTHEST_STEP_M);
            let free = self
                .nearest(position, reach)
                .map_or(reach, |(near, _)| near)
                - radius;
            let step = length.min(free.max(radius / 2.0));
            let candidate = position + direction * step;
            let Some(next) = self.pushed_out(candidate, position, radius) else {
                break;
            };
            let gained = next - position;
            if gained.dot(direction) <= step * 1.0e-3 || gained.dot(wanted) <= step * 1.0e-3 {
                break;
            }
            remaining -= direction * step;
            if let Some(normal) = (next - candidate).try_normalize() {
                remaining -= normal * remaining.dot(normal).min(0.0);
            }
            position = next;
        }
        position
    }

    pub fn free_height(&self, point: DVec3, radius: f64) -> f64 {
        let step = radius.max(0.5);
        let mut height = point.z;
        while height < self.top() + radius && !self.is_free(point.truncate().extend(height), radius)
        {
            height += step;
        }
        height
    }

    pub(super) fn is_open(&self, from: DVec3, low: f64, high: f64) -> bool {
        const DIRECTIONS: u32 = 16;
        (0..DIRECTIONS).any(|step| {
            let angle = f64::from(step) / f64::from(DIRECTIONS) * std::f64::consts::TAU;
            let along = DVec2::from_angle(angle);
            (1..=(OPEN_ALONG_M * 2.0) as u32).all(|half| {
                let ahead = from.truncate() + along * f64::from(half) / 2.0;
                [low, high]
                    .iter()
                    .all(|height| self.nearest(ahead.extend(*height), 0.3).is_none())
                    && !self.is_inside_building(ahead, low, high)
            })
        })
    }

    pub fn way_out(&self, point: DVec3, radius: f64) -> DVec3 {
        let above = point.truncate().extend(self.free_height(point, radius));
        let climb = above.z - point.z;
        let beside = |room: f64| {
            self.search_rings(point.truncate(), climb, |at| {
                let there = at.extend(point.z);
                self.is_free(there, radius + room) && self.is_open(there, point.z, point.z)
            })
        };
        beside(ELBOW_ROOM_M)
            .or_else(|| beside(0.0))
            .map_or(above, |at| at.extend(point.z))
    }

    pub(super) fn search_rings(
        &self,
        centre: DVec2,
        farthest: f64,
        is_good: impl Fn(DVec2) -> bool,
    ) -> Option<DVec2> {
        const DIRECTIONS: u32 = 24;
        let mut distance = 0.25;
        while distance < farthest.min(200.0) {
            let found = (0..DIRECTIONS)
                .map(|step| {
                    let angle = f64::from(step) / f64::from(DIRECTIONS) * std::f64::consts::TAU;
                    centre + DVec2::from_angle(angle) * distance
                })
                .find(|at| is_good(*at));
            if found.is_some() {
                return found;
            }
            distance += (distance * 0.2).max(0.25);
        }
        None
    }
}
