use std::f32::consts::TAU;

use earth_core::vegetation::Species;
use glam::{Vec2, Vec3, vec2, vec3};

use super::mesh::{ASPECT, LEAF, Models, Point, curve};
use super::random::Random;

const GOLDEN_ANGLE: f32 = 2.399_963;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Detail {
    Near,
    Reduced,
    Middle,
    Coarse,
    Blob,
}

struct Crown {
    fork: f32,
    middle: f32,
    half_height: f32,
    width: f32,
    clumps: usize,
    clump: f32,
    cards: usize,
    card: f32,
    flatness: f32,
    trunk: f32,
}

struct Clump {
    center: Vec3,
    radius: f32,
}

impl Crown {
    fn of(species: Species) -> Self {
        let values = match species {
            Species::Mango => (0.20, 0.62, 0.37, 0.95, 22, 0.37, 520, 0.20, 0.0, 0.085),
            Species::Oiti => (0.26, 0.64, 0.34, 0.95, 26, 0.32, 520, 0.165, 0.0, 0.07),
            Species::Ficus => (0.19, 0.60, 0.39, 1.0, 28, 0.32, 560, 0.17, 0.1, 0.095),
            Species::Flamboyant => (0.34, 0.83, 0.15, 1.08, 22, 0.34, 400, 0.24, 0.75, 0.08),
            Species::Mangrove => (0.30, 0.66, 0.32, 0.88, 20, 0.31, 440, 0.165, 0.1, 0.055),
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

    fn center(&self) -> Vec3 {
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

    fn shade(&self, point: Vec3) -> f32 {
        let depth = smooth(0.3, 1.0, self.depth(point));
        let height = smooth(-1.0, 1.0, (point.z - self.middle) / self.half_height);
        (0.26 + 0.5 * depth + 0.3 * height).min(1.0)
    }
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn clumps(crown: &Crown, random: &mut Random) -> Vec<Clump> {
    let count = crown.clumps;
    let phase = random.between(0.0, TAU);
    let gap = random.between(0.0, TAU);
    (0..count)
        .map(|index| {
            let inner = index % 6 == 5;
            let height = 1.0 - 1.85 * (index as f32 + 0.5) / count as f32;
            let height = (height + random.between(-0.12, 0.12)).clamp(-0.9, 1.0);
            let ring = (1.0 - height * height).max(0.0).sqrt();
            let angle = phase + GOLDEN_ANGLE * index as f32 + random.between(-0.35, 0.35);
            let radius = crown.clump * random.between(0.75, 1.2);
            let opening = if (angle - gap).rem_euclid(TAU) < 0.9 {
                0.72
            } else {
                1.0
            };
            let reach = if inner {
                random.between(0.2, 0.55)
            } else {
                random.between(0.72, 1.12) * opening
            };
            let across = (crown.width - radius * 0.8) * reach;
            let up = (crown.half_height - radius * 0.8).max(0.05) * reach.max(0.75);
            let center = crown.center()
                + vec3(
                    angle.cos() * ring * across,
                    angle.sin() * ring * across,
                    height * up,
                );
            Clump { center, radius }
        })
        .collect()
}

fn trunk(models: &mut Models, crown: &Crown, random: &mut Random, sides: u32) -> Vec3 {
    let lean = vec3(
        random.between(-0.09, 0.09),
        random.between(-0.09, 0.09),
        0.0,
    );
    let knee = vec3(lean.x, lean.y, crown.fork);
    let bend = vec3(-lean.x * 0.6, -lean.y * 0.6, crown.fork * 0.55);
    let radius = crown.trunk;
    let mut path = curve(Vec3::ZERO, bend, knee, (radius, radius * 0.72), 4);
    path[0].1 *= 1.28;
    path.insert(1, (path[0].0.lerp(path[1].0, 0.3), radius * 1.02));
    models.tube(&path, sides, 1.0);
    knee
}

fn branches(
    models: &mut Models,
    crown: &Crown,
    clumps: &[Clump],
    knee: Vec3,
    detail: Detail,
    random: &mut Random,
) {
    let limbs = 5;
    let turn = random.between(0.0, TAU);
    let mut joints = Vec::new();
    for limb in 0..limbs {
        let angle = turn + TAU * limb as f32 / limbs as f32 + random.between(-0.4, 0.4);
        let reach = crown.width * random.between(0.3, 0.5);
        let rise = crown.middle + crown.half_height * random.between(-0.45, 0.15);
        let tip = vec3(
            knee.x + angle.cos() * reach,
            knee.y + angle.sin() * reach,
            rise.max(knee.z + 0.1),
        );
        let bend = knee.lerp(tip, 0.45) + vec3(0.0, 0.0, (rise - knee.z) * 0.22);
        let thick = (crown.trunk * 0.55, crown.trunk * 0.3);
        if matches!(detail, Detail::Near | Detail::Reduced) {
            let (sides, steps) = if detail == Detail::Near {
                (7, 4)
            } else {
                (4, 2)
            };
            models.tube(&curve(knee, bend, tip, thick, steps), sides, 0.9);
        }
        joints.push(tip);
    }
    if !matches!(detail, Detail::Near) {
        return;
    }
    for clump in clumps {
        let joint = joints
            .iter()
            .copied()
            .min_by(|a, b| {
                a.distance(clump.center)
                    .total_cmp(&b.distance(clump.center))
            })
            .unwrap_or(knee);
        let bend = joint.lerp(clump.center, 0.5)
            + vec3(
                random.between(-0.08, 0.08),
                random.between(-0.08, 0.08),
                random.between(0.02, 0.2),
            );
        let thick = (crown.trunk * 0.26, crown.trunk * 0.1);
        let shade = crown.shade(clump.center.lerp(joint, 0.5));
        models.tube(&curve(joint, bend, clump.center, thick, 3), 5, shade);
        for _ in 0..3 {
            let out = vec3(
                random.between(-1.0, 1.0),
                random.between(-1.0, 1.0),
                random.between(-0.5, 0.9),
            )
            .normalize_or(Vec3::Z);
            let end = clump.center + out * clump.radius * 0.85;
            let thin = (crown.trunk * 0.09, crown.trunk * 0.03);
            let middle = clump.center.lerp(end, 0.5) + Vec3::Z * 0.04;
            models.tube(&curve(clump.center, middle, end, thin, 2), 3, shade);
        }
    }
}

fn card(
    models: &mut Models,
    crown: &Crown,
    clump: &Clump,
    position: Vec3,
    half: f32,
    bent: bool,
    random: &mut Random,
) {
    let outward = (position - clump.center).normalize_or(Vec3::Z);
    let tilt = vec3(
        random.between(-0.8, 0.8),
        random.between(-0.8, 0.8),
        random.between(-0.2, 1.0),
    );
    let facing = (outward + tilt)
        .normalize_or(Vec3::Z)
        .lerp(Vec3::Z, crown.flatness)
        .normalize_or(Vec3::Z);
    let (right, up) = facing.any_orthonormal_pair();
    let (sin, cos) = random.between(0.0, TAU).sin_cos();
    let (right, up) = (right * cos + up * sin, up * cos - right * sin);
    let shade = crown.shade(position);
    let sway = (position.z / ASPECT).powi(2) + 0.15;
    let columns: &[f32] = if bent {
        &[-1.0, 0.0, 1.0]
    } else {
        &[-1.0, 1.0]
    };
    let fold = half * random.between(0.18, 0.34);
    let flip = random.between(0.0, 1.0) < 0.5;
    let rows: Vec<[u32; 2]> = columns
        .iter()
        .map(|&x| {
            [-1.0, 1.0].map(|y: f32| {
                let offset = (right * x + up * y) * half - facing * fold * x.abs();
                let vertex = position + offset;
                let normal = ((vertex - clump.center).normalize_or(Vec3::Z) * 0.55
                    + (vertex - crown.center()).normalize_or(Vec3::Z) * 0.55
                    + Vec3::Z * 0.2
                    + facing * 0.15)
                    .normalize_or(Vec3::Z);
                let mut uv = vec2(x, y) * 0.5 + Vec2::splat(0.5);
                if flip {
                    uv.x = 1.0 - uv.x;
                }
                let point = Point {
                    center: position,
                    offset,
                };
                models.vertex(point, LEAF, shade, normal, sway, uv)
            })
        })
        .collect();
    for pair in rows.windows(2) {
        models.quad([pair[0][0], pair[1][0], pair[1][1], pair[0][1]]);
    }
}

fn foliage(
    models: &mut Models,
    crown: &Crown,
    clumps: &[Clump],
    detail: Detail,
    random: &mut Random,
) {
    let (cards, size) = match detail {
        Detail::Near => (crown.cards, 1.0),
        Detail::Reduced => (crown.cards * 3 / 10, 1.7),
        Detail::Middle => (crown.cards / 8, 2.4),
        Detail::Coarse => (crown.cards / 16, 3.0),
        Detail::Blob => (8, 4.6),
    };
    let weights: f32 = clumps.iter().map(|clump| clump.radius.powi(2)).sum();
    let mut owed = 0.0;
    for clump in clumps {
        owed += cards as f32 * clump.radius.powi(2) / weights;
        let count = owed.floor() as usize;
        owed -= count as f32;
        for index in 0..count {
            let height = 1.0 - 2.0 * (index as f32 + 0.5) / count as f32;
            let ring = (1.0 - height * height).max(0.0).sqrt();
            let angle = GOLDEN_ANGLE * index as f32 + random.between(-0.5, 0.5);
            let reach = if index % 4 == 3 {
                random.between(0.2, 0.6)
            } else {
                random.between(0.7, 1.08)
            };
            let squash = 1.0 - crown.flatness * 0.6;
            let position = clump.center
                + vec3(angle.cos() * ring, angle.sin() * ring, height * squash)
                    * clump.radius
                    * reach;
            let half = crown.card * size * random.between(0.75, 1.2);
            let highest = ASPECT - half * 0.55;
            let position = position.with_z(position.z.min(highest));
            card(
                models,
                crown,
                clump,
                position,
                half,
                detail == Detail::Near,
                random,
            );
        }
    }
}

fn prop_roots(models: &mut Models, detail: Detail, random: &mut Random) {
    let roots = if detail == Detail::Near { 16 } else { 7 };
    let sides = if detail == Detail::Near { 5 } else { 3 };
    for root in 0..roots {
        let angle = TAU * root as f32 / roots as f32 + random.between(-0.3, 0.3);
        let out = vec3(angle.cos(), angle.sin(), 0.0);
        let start = Vec3::Z * ASPECT * random.between(0.10, 0.27);
        let end = out * random.between(0.35, 0.8);
        let bend = out * random.between(0.3, 0.55) + Vec3::Z * start.z * 1.15;
        models.tube(&curve(start, bend, end, (0.032, 0.014), 6), sides, 0.8);
    }
}

pub fn broadleaf(models: &mut Models, species: Species, variant: u64, detail: Detail) {
    let crown = Crown::of(species);
    let mut random = Random::new(species as u64 * 97 + variant * 1009 + 7);
    let clumps = clumps(&crown, &mut random);
    let sides = match detail {
        Detail::Near => 10,
        Detail::Reduced => 6,
        _ => 3,
    };
    if detail != Detail::Blob {
        let knee = trunk(models, &crown, &mut random, sides);
        branches(models, &crown, &clumps, knee, detail, &mut random);
    }
    if species == Species::Mangrove && matches!(detail, Detail::Near | Detail::Reduced) {
        prop_roots(models, detail, &mut random);
    }
    foliage(models, &crown, &clumps, detail, &mut random);
}
