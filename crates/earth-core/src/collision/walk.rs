use glam::{DVec2, DVec3};

use super::geometry::{Slice, closest_on_polygon, height_on, is_cap};
use super::motion::{ELBOW_ROOM_M, SKIN_M};
use super::world::World;

pub const STEP_M: f64 = 0.45;
pub const HEAD_ABOVE_FEET_M: f64 = 2.0;
const DECK_STEP_M: f64 = 1.6;
const RAMP_REACH_M: f64 = 14.0;
const ON_THE_GROUND_M: f64 = 0.3;
const MOST_STEPS: usize = 4_000;
const PUSHES: usize = 8;

#[derive(Clone, Copy, Debug)]
pub struct Footing {
    pub at: DVec2,
    pub feet: f64,
}

impl World {
    fn step_over(&self, is_bridge: bool, is_on_ground: bool, near_ramp: bool) -> f64 {
        if is_bridge && is_on_ground && near_ramp {
            DECK_STEP_M
        } else {
            STEP_M
        }
    }

    pub fn contact(
        &self,
        footing: Footing,
        [step, head]: [f64; 2],
        is_on_ground: bool,
        radius: f64,
    ) -> Option<(f64, DVec2)> {
        self.obstacle_between(footing, [step, head], is_on_ground, radius)
    }

    fn obstacle(
        &self,
        at: DVec2,
        feet: f64,
        is_on_ground: bool,
        reach: f64,
    ) -> Option<(f64, DVec2)> {
        self.obstacle_between(
            Footing { at, feet },
            [STEP_M, HEAD_ABOVE_FEET_M],
            is_on_ground,
            reach,
        )
    }

    fn obstacle_between(
        &self,
        Footing { at, feet }: Footing,
        [low_step, head]: [f64; 2],
        is_on_ground: bool,
        reach: f64,
    ) -> Option<(f64, DVec2)> {
        let mut best: Option<(f64, DVec2)> = None;
        self.around(at, reach, &mut |triangle, corners, sheet, offset| {
            let near_ramp = triangle.is_bridge
                && sheet
                    .ramps
                    .iter()
                    .any(|ramp| ramp.distance(at + offset) < RAMP_REACH_M);
            let allowed = self.step_over(triangle.is_bridge, is_on_ground, near_ramp);
            let step = if allowed > STEP_M { allowed } else { low_step };
            let Some(slice) = Slice::of(corners, feet + step + SKIN_M, feet + head) else {
                return;
            };
            let closest = slice.closest(at);
            let distance = at.distance(closest);
            if distance < best.map_or(reach, |(nearest, _)| nearest) {
                best = Some((distance, closest));
            }
        });
        best
    }

    pub fn support(&self, at: DVec2, feet: f64, surface: f64, radius: f64) -> f64 {
        let is_on_ground = feet <= surface + ON_THE_GROUND_M;
        let mut support = surface;
        self.around(at, radius, &mut |triangle, corners, sheet, offset| {
            if !is_cap(corners) {
                return;
            }
            let flat = corners.map(DVec3::truncate);
            let closest = closest_on_polygon(at, &flat);
            if at.distance(closest) > radius - SKIN_M {
                return;
            }
            let near_ramp = triangle.is_bridge
                && sheet
                    .ramps
                    .iter()
                    .any(|ramp| ramp.distance(at + offset) < RAMP_REACH_M);
            let step = self.step_over(triangle.is_bridge, is_on_ground, near_ramp);
            let top = height_on(corners, closest);
            if top <= feet + step + SKIN_M {
                support = support.max(top);
            }
        });
        support
    }

    pub fn can_stand(&self, footing: Footing, radius: f64) -> bool {
        let Footing { at, feet } = footing;
        self.obstacle(at, feet, false, radius - 2.0 * SKIN_M)
            .is_none()
            && !self.is_inside_building(at, feet + STEP_M, feet + HEAD_ABOVE_FEET_M)
    }

    pub fn walk(
        &self,
        from: Footing,
        to: DVec2,
        radius: f64,
        surface: &dyn Fn(DVec2) -> f64,
    ) -> Footing {
        let mut here = from;
        let mut remaining = to - from.at;
        let wanted = remaining.normalize_or_zero();
        for _ in 0..MOST_STEPS {
            let length = remaining.length();
            let Some(direction) = remaining.try_normalize() else {
                break;
            };
            let step = length.min(radius / 2.0);
            let candidate = here.at + direction * step;
            let is_on_ground = here.feet <= surface(here.at) + ON_THE_GROUND_M;
            let Some(next) = self.stepped_out(candidate, here, is_on_ground, radius) else {
                break;
            };
            let gained = next - here.at;
            if gained.dot(direction) <= step * 1.0e-3 || gained.dot(wanted) <= step * 1.0e-3 {
                break;
            }
            remaining -= direction * step;
            if let Some(normal) = (next - candidate).try_normalize() {
                remaining -= normal * remaining.dot(normal).min(0.0);
            }
            let support = self.support(next, here.feet, surface(next), radius);
            here = Footing {
                at: next,
                feet: here.feet.max(support),
            };
        }
        here
    }

    fn stepped_out(
        &self,
        candidate: DVec2,
        before: Footing,
        is_on_ground: bool,
        radius: f64,
    ) -> Option<DVec2> {
        let mut point = candidate;
        for _ in 0..PUSHES {
            let Some((distance, closest)) = self.obstacle(point, before.feet, is_on_ground, radius)
            else {
                return Some(point);
            };
            if distance > radius - SKIN_M {
                return Some(point);
            }
            let away = (point - closest)
                .try_normalize()
                .or_else(|| (before.at - closest).try_normalize())?;
            point = closest + away * radius;
        }
        self.obstacle(point, before.feet, is_on_ground, radius - 2.0 * SKIN_M)
            .is_none()
            .then_some(point)
    }

    pub fn place_to_stand(
        &self,
        footing: Footing,
        radius: f64,
        surface: &dyn Fn(DVec2) -> f64,
    ) -> Option<Footing> {
        let standing = |at: DVec2| Footing {
            at,
            feet: surface(at),
        };
        let free = |at: DVec2, room: f64| self.can_stand(standing(at), radius + room);
        let open = |at: DVec2| {
            let feet = surface(at);
            self.is_open(
                at.extend(0.0),
                feet + STEP_M + SKIN_M,
                feet + HEAD_ABOVE_FEET_M,
            )
        };
        self.search_rings(footing.at, f64::INFINITY, |at| {
            free(at, ELBOW_ROOM_M) && open(at)
        })
        .or_else(|| self.search_rings(footing.at, f64::INFINITY, |at| free(at, 0.0) && open(at)))
        .or_else(|| self.search_rings(footing.at, f64::INFINITY, |at| free(at, 0.0)))
        .map(standing)
    }
}
