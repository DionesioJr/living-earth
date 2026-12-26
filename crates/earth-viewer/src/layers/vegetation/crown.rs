use std::f32::consts::TAU;

use earth_core::vegetation::Species;
use glam::{Vec3, vec3};

use super::mesh::ASPECT;
use super::random::Random;

const GOLDEN_ANGLE: f32 = 2.399_963;

pub struct Crown {
    pub fork: f32,
    pub middle: f32,
    pub half_height: f32,
    pub width: f32,
    pub clumps: usize,
    pub clump: f32,
    pub cards: usize,
    pub card: f32,
    pub flatness: f32,
    pub trunk: f32,
}

pub struct Clump {
    pub center: Vec3,
    pub radius: f32,
}

impl Crown {
    pub fn of(species: Species) -> Self {
        let values = match species {
            Species::Mango => (0.20, 0.62, 0.37, 0.95, 30, 0.33, 1_150, 0.125, 0.0, 0.085),
            Species::Oiti => (0.26, 0.64, 0.34, 0.95, 34, 0.29, 1_200, 0.105, 0.0, 0.07),
            Species::Ficus => (0.19, 0.60, 0.39, 1.0, 36, 0.29, 1_250, 0.11, 0.1, 0.095),
            Species::Flamboyant => (0.34, 0.83, 0.15, 1.08, 30, 0.31, 850, 0.16, 0.75, 0.08),
            Species::Mangrove => (0.30, 0.66, 0.32, 0.88, 28, 0.28, 950, 0.11, 0.1, 0.055),
            Species::Palm => (0.8, 0.9, 0.1, 1.0, 0, 0.0, 0, 0.0, 0.0, 0.07),
        };
        let (fork, middle, half_height, width, clumps, clump, cards, card, flatness, trunk) =
            values;
        Self {
            fork: fork * ASPECT,
            middle: middle * ASPECT,
            half_height: half_height * ASPECT,
            width,
            clumps,
            clump,
            cards,
            card,
            flatness,
            trunk,
        }
    }

    pub fn center(&self) -> Vec3 {
        vec3(0.0, 0.0, self.middle)
    }

    fn depth(&self, point: Vec3) -> f32 {
        let from = point - self.center();
        vec3(
            from.x / self.width,
            from.y / self.width,
            from.z / self.half_height,
        )
        .length()
    }

    pub fn shade(&self, point: Vec3) -> f32 {
        let depth = smooth(0.3, 1.05, self.depth(point));
        let height = smooth(-1.0, 1.0, (point.z - self.middle) / self.half_height);
        (0.22 + 0.52 * depth + 0.34 * height).min(1.0)
    }
}

pub fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn clumps(crown: &Crown, random: &mut Random) -> Vec<Clump> {
    let count = crown.clumps;
    let phase = random.between(0.0, TAU);
    let gaps = [random.between(0.0, TAU), random.between(0.0, TAU)];
    let lopsided = vec3(
        random.between(-0.14, 0.14),
        random.between(-0.14, 0.14),
        0.0,
    );
    (0..count)
        .map(|index| {
            let inner = index % 6 == 5;
            let height = 1.0 - 1.85 * (index as f32 + 0.5) / count as f32;
            let height = (height + random.between(-0.2, 0.2)).clamp(-0.95, 1.0);
            let ring = (1.0 - height * height).max(0.0).sqrt();
            let angle = phase + GOLDEN_ANGLE * index as f32 + random.between(-0.45, 0.45);
            let radius = crown.clump * random.between(0.55, 1.3);
            let is_gap = gaps.iter().any(|gap| (angle - gap).rem_euclid(TAU) < 0.55);
            let opening = if is_gap { 0.62 } else { 1.0 };
            let reach = if inner {
                random.between(0.2, 0.55)
            } else {
                random.between(0.6, 1.24) * opening
            };
            let across = (crown.width - radius * 0.7) * reach;
            let up = (crown.half_height - radius * 0.7).max(0.05) * reach.clamp(0.75, 1.1);
            let center = crown.center()
                + lopsided * (1.0 - height.abs())
                + vec3(
                    angle.cos() * ring * across,
                    angle.sin() * ring * across,
                    height * up + random.between(-0.08, 0.08),
                );
            Clump { center, radius }
        })
        .collect()
}
