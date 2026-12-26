mod described;
mod emit;
mod ground;
mod houses;
mod plan;
mod towers;
mod walls;

use std::sync::Arc;

use glam::{DVec3, Vec3};

pub use emit::ReliefVertex;
pub use walls::{ReliefWall, WallSet};

use super::StyleBook;
use emit::Emitter;
use plan::Plan;

const LARGEST_HOLE_REACH_M: f32 = 400.0;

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
            plan::lay_out(&mut plan, wall, styles);
            let kept = emitter.mark();
            emitter.wall(wall, offset, &plan);
            if emitter.triangles() > limits.triangles {
                emitter.rewind(kept);
                built_reach = (distance - 1.0).max(0.0);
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

#[cfg(test)]
mod tests;
