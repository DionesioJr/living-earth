use std::f32::consts::TAU;

use glam::{Vec3, vec2, vec3};

use super::broadleaf::Detail;
use super::mesh::{ASPECT, LEAF, Models, Point};
use super::random::Random;

const GOLDEN_ANGLE: f32 = 2.399_963;
const CROWN_HEIGHT: f32 = 0.82 * ASPECT;

fn frond(
    models: &mut Models,
    top: Vec3,
    heading: f32,
    rise: f32,
    length: f32,
    shade: f32,
    segments: u32,
) {
    let (sin, cos) = heading.sin_cos();
    let (out, across) = (vec3(cos, sin, 0.0), vec3(-sin, cos, 0.0));
    let row = |models: &mut Models, along: f32| {
        let droop = rise * along - (0.35 + rise.max(0.0) * 0.45) * along * along;
        let spine = (out * along + Vec3::Z * droop) * length;
        let width = 0.3 * (1.0 - 0.15 * along) * length;
        let slope = (out + Vec3::Z * (rise - 2.0 * (0.35 + rise.max(0.0) * 0.45) * along))
            .normalize_or(out);
        let above = across.cross(slope).normalize_or(Vec3::Z);
        let above = if above.z < 0.0 { -above } else { above };
        [-1.0_f32, 0.0, 1.0].map(|side| {
            let hang = side.abs() * width * (0.25 + 0.35 * along);
            let offset = spine + across * side * width - Vec3::Z * hang;
            let uv = vec2(along * 0.99 + 0.005, side * 0.49 + 0.5);
            let normal = (above + across * side * 0.45).normalize_or(Vec3::Z);
            let point = Point {
                center: top,
                offset,
            };
            models.vertex(point, LEAF, shade, normal, 0.9 + along * 1.4, uv)
        })
    };
    let mut last = row(models, 0.0);
    for segment in 1..=segments {
        let next = row(models, segment as f32 / segments as f32);
        for side in 0..2 {
            models.quad([last[side], last[side + 1], next[side + 1], next[side]]);
        }
        last = next;
    }
}

pub fn palm(models: &mut Models, variant: u64, detail: Detail) {
    let (sides, joints, fronds, segments) = match detail {
        Detail::Near => (12, 14, 22, 12),
        Detail::Reduced => (6, 5, 18, 6),
        Detail::Middle => (4, 3, 11, 4),
        Detail::Coarse => (3, 2, 8, 3),
        Detail::Blob => (3, 1, 6, 2),
    };
    let mut random = Random::new(variant * 733 + 31);
    let lean = random.between(0.12, 0.42);
    let toward = random.between(0.0, TAU);
    let lean = vec3(toward.cos(), toward.sin(), 0.0) * lean;
    let trunk: Vec<(Vec3, f32)> = (0..=joints)
        .map(|joint| {
            let along = joint as f32 / joints as f32;
            let center = Vec3::Z * CROWN_HEIGHT * along + lean * along.powf(1.7);
            let swell = (1.0 - along * 2.5).max(0.0) * 0.05;
            let ridge = if joint % 2 == 0 { 0.0 } else { 0.006 };
            (center, 0.072 - 0.022 * along + swell + ridge)
        })
        .collect();
    models.tube(&trunk, sides, 1.0);
    let top = trunk[trunk.len() - 1].0;
    let turn = random.between(0.0, TAU);
    for index in 0..fronds {
        let age = index as f32 / (fronds - 1) as f32;
        let rise = 1.3 - 1.85 * age + random.between(-0.18, 0.18);
        let length = random.between(0.95, 1.15) * if age < 0.15 { 0.8 } else { 1.0 };
        let reach = length.min((ASPECT - top.z) / (0.4 * rise.max(0.6)));
        let heading = turn + GOLDEN_ANGLE * index as f32;
        let shade = 1.0 - 0.3 * age;
        frond(models, top, heading, rise, reach.max(0.7), shade, segments);
    }
    if detail == Detail::Near {
        for nut in 0..6 {
            let angle = TAU * nut as f32 / 6.0 + random.between(-0.4, 0.4);
            let center = top + vec3(angle.cos() * 0.09, angle.sin() * 0.09, -0.13);
            let path: Vec<(Vec3, f32)> = (0..=5)
                .map(|ring| {
                    let height = ring as f32 / 5.0 * 2.0 - 1.0;
                    let radius = 0.068 * (1.0 - height * height).max(0.04).sqrt();
                    (center + Vec3::Z * height * 0.075, radius)
                })
                .collect();
            models.tube(&path, 8, 0.75);
        }
        let heart = [(top - Vec3::Z * 0.12, 0.05), (top + Vec3::Z * 0.2, 0.02)];
        models.tube(&heart, 8, 0.9);
    }
}
