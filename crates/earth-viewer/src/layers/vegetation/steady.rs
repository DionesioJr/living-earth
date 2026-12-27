use std::hash::{DefaultHasher, Hasher};

use glam::DVec3;

use crate::camera::Pose;

const TURN_COSINE: f64 = 0.998_629_534_754_574;
const TURN_MARGIN: f64 = 0.055;

#[derive(Clone, Copy, PartialEq)]
pub struct Steady {
    eye: DVec3,
    forward: DVec3,
    up: DVec3,
    signature: u64,
    move_m: f64,
}

impl Steady {
    pub fn new(pose: &Pose, move_m: f64, describe: impl FnOnce(&mut DefaultHasher)) -> Self {
        let mut hasher = DefaultHasher::new();
        describe(&mut hasher);
        Self {
            eye: pose.eye,
            forward: pose.forward,
            up: pose.up,
            signature: hasher.finish(),
            move_m,
        }
    }

    pub fn still_serves(&self, now: &Self) -> bool {
        self.signature == now.signature
            && self.eye.distance(now.eye) <= self.move_m
            && self.forward.dot(now.forward) >= TURN_COSINE
            && self.up.dot(now.up) >= TURN_COSINE
    }

    pub fn widened(&self, position: DVec3, radius: f64) -> f64 {
        radius + self.move_m + position.length() * TURN_MARGIN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_margin_covers_every_turn_that_keeps_the_list() {
        assert!(TURN_COSINE.acos().tan() < TURN_MARGIN);
    }
}
