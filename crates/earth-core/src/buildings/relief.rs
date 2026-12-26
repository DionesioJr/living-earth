mod balcony;
mod described;
mod eaves;
mod emit;
mod ground;
mod houses;
mod plan;
mod probe;
mod rooftops;
mod surfaces;
mod towers;
mod walls;

use std::sync::Arc;

use glam::{DVec3, Vec3};

pub use emit::ReliefVertex;
pub use probe::{PROBE_CELLS, Probe};
pub use walls::{ReliefWall, WallSet};

use super::StyleBook;
use emit::Emitter;
use plan::Plan;
use surfaces::Roof;

const LARGEST_HOLE_REACH_M: f32 = 400.0;
const DETAIL_REACH_M: f32 = 55.0;
const EAVE_REACH_M: f32 = 200.0;
const CLOSE_ROOF_M: f32 = 220.0;
const UNSEEN_PER_METRE: f32 = 0.0006;

#[derive(Clone, Copy, Debug)]
pub struct ReliefLimits {
    pub reach_m: f64,
    pub triangles: usize,
}

#[derive(Default)]
pub struct ReliefMesh {
    pub origin: DVec3,
    pub vertices: Vec<ReliefVertex>,
    pub indices: Vec<u32>,
    pub casting_indices: Vec<u32>,
    pub reach_m: f64,
    pub walls: usize,
}

impl ReliefMesh {
    pub fn build(
        sets: &[Arc<WallSet>],
        styles: &StyleBook,
        eye: DVec3,
        limits: ReliefLimits,
    ) -> Self {
        let reach = (limits.reach_m as f32).min(LARGEST_HOLE_REACH_M);
        let mut near: Vec<(f32, Vec3, &ReliefWall)> = Vec::new();
        for set in sets {
            let offset = (set.center - eye).as_vec3();
            for wall in &set.walls {
                let distance = wall.distance(offset);
                if distance <= reach {
                    near.push((distance, offset, wall));
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut emitter = Emitter::default();
        let mut plan = Plan::default();
        let mut built = 0;
        let mut built_reach = reach;
        for (distance, offset, wall) in near {
            plan.clear();
            plan.is_close = distance < DETAIL_REACH_M;
            plan::lay_out(&mut plan, wall, styles);
            let kept = emitter.mark();
            emitter.smallest_m = if plan.is_close {
                0.0
            } else {
                distance * UNSEEN_PER_METRE
            };
            emitter.wall(wall, offset, &plan);
            if emitter.triangles() > limits.triangles - limits.triangles / 10 {
                emitter.rewind(kept);
                built_reach = (distance - 1.0).max(0.0);
                break;
            }
            built += 1;
        }
        eave_roofs(
            &mut emitter,
            sets,
            eye,
            built_reach.min(EAVE_REACH_M),
            limits.triangles,
        );
        Self {
            origin: eye,
            vertices: emitter.vertices,
            indices: emitter.indices,
            casting_indices: emitter.casting,
            reach_m: f64::from(built_reach),
            walls: built,
        }
    }

    pub fn rooftops(sets: &[Arc<WallSet>], eye: DVec3, limits: ReliefLimits) -> Self {
        let reach = limits.reach_m as f32;
        let mut near: Vec<(f32, Vec3, &Roof)> = Vec::new();
        for set in sets {
            let offset = (set.center - eye).as_vec3();
            for roof in &set.roofs {
                let distance = (roof.centre() + offset).length();
                if distance <= reach {
                    near.push((distance, offset, roof));
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut emitter = Emitter::default();
        let mut built_reach = reach;
        let mut built = 0;
        for (distance, offset, roof) in near {
            let kept = emitter.mark();
            rooftops::lay_out(&mut emitter, roof, offset, distance < CLOSE_ROOF_M);
            if emitter.triangles() > limits.triangles {
                emitter.rewind(kept);
                built_reach = distance;
                break;
            }
            built += 1;
        }
        Self {
            origin: eye,
            vertices: emitter.vertices,
            indices: emitter.indices,
            casting_indices: emitter.casting,
            reach_m: f64::from(built_reach),
            walls: built,
        }
    }

    pub fn triangles(&self) -> usize {
        (self.indices.len() + self.casting_indices.len()) / 3
    }
}

fn eave_roofs(
    emitter: &mut Emitter,
    sets: &[Arc<WallSet>],
    eye: DVec3,
    reach: f32,
    triangles: usize,
) {
    for set in sets {
        let offset = (set.center - eye).as_vec3();
        for roof in &set.roofs {
            let distance = (roof.centre() + offset).length();
            if distance > reach {
                continue;
            }
            let kept = emitter.mark();
            eaves::lay_out(emitter, roof, offset, distance < DETAIL_REACH_M);
            if emitter.triangles() > triangles {
                emitter.rewind(kept);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
