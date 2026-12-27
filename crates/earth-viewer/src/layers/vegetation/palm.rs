use std::f32::consts::TAU;

use glam::{Vec2, Vec3, vec2, vec3};

use super::broadleaf::Detail;
use super::mesh::{ASPECT, Models, Point, SOLID};
use super::random::Random;

const GOLDEN_ANGLE: f32 = 2.399_963;
const CROWN_HEIGHT: f32 = 0.79 * ASPECT;
const STRIPS: f32 = 8.0;
const DRY: usize = 4;
const HUSK: usize = 5;
const RIB: usize = 6;
const FIBRE: usize = 7;
const TRUNK_TOP_SWAY: f32 = 0.27;
const HIGHEST: f32 = 1.07;

struct Shape {
    sides: u32,
    joints: u32,
    fronds: u32,
    dry: u32,
    spine: u32,
    leaflets: u32,
    leaflet_width: f32,
    is_bent: bool,
    nuts: u32,
}

impl Shape {
    fn of(detail: Detail) -> Self {
        let values = match detail {
            Detail::Near => (14, 30, 28, 3, 12, 46, 0.036, true, 11),
            Detail::Reduced => (8, 12, 24, 2, 7, 19, 0.066, false, 6),
            Detail::Middle => (5, 5, 18, 1, 4, 8, 0.13, false, 0),
            Detail::Coarse => (3, 2, 11, 0, 3, 5, 0.18, false, 0),
            Detail::Blob => (3, 1, 7, 0, 2, 4, 0.22, false, 0),
        };
        let (sides, joints, fronds, dry, spine, leaflets, leaflet_width, is_bent, nuts) = values;
        Self {
            sides,
            joints,
            fronds,
            dry,
            spine,
            leaflets,
            leaflet_width,
            is_bent,
            nuts,
        }
    }
}

struct Frond {
    top: Vec3,
    heading: f32,
    rise: f32,
    bend: f32,
    length: f32,
    hang: f32,
    shade: f32,
    strip: usize,
}

fn softened(height: f32, limit: f32) -> f32 {
    let knee = limit * 0.55;
    if height <= knee {
        return height;
    }
    knee + (limit - knee) * (1.0 - (-(height - knee) / (limit - knee)).exp())
}

fn strip_uv(strip: usize, along: f32, across: f32) -> Vec2 {
    vec2(
        along * 0.96 + 0.02,
        (strip as f32 + 0.5 + across * 0.3) / STRIPS,
    )
}

impl Frond {
    fn spine(&self, share: f32) -> (Vec3, Vec3) {
        let (sin, cos) = self.heading.sin_cos();
        let out = vec3(cos, sin, 0.0);
        let steps = 8;
        let mut at = Vec3::ZERO;
        for step in 0..steps {
            let middle = (step as f32 + 0.5) / steps as f32 * share;
            let slope = self.rise - self.bend * middle * middle.sqrt();
            at +=
                (out * slope.cos() + Vec3::Z * slope.sin()) * (self.length * share / steps as f32);
        }
        let slope = self.rise - self.bend * share * share.sqrt();
        (at, out * slope.cos() + Vec3::Z * slope.sin())
    }

    fn across(&self) -> Vec3 {
        let (sin, cos) = self.heading.sin_cos();
        vec3(-sin, cos, 0.0)
    }

    fn vertex(&self, models: &mut Models, offset: Vec3, normal: Vec3, share: f32, uv: Vec2) -> u32 {
        let offset = offset.with_z(softened(offset.z, ASPECT * HIGHEST - self.top.z));
        let point = Point {
            center: self.top,
            offset,
        };
        let sway = TRUNK_TOP_SWAY + share * 1.7;
        models.vertex(point, SOLID, self.shade, normal, sway, uv)
    }

    fn rib(&self, models: &mut Models, segments: u32) {
        let across = self.across();
        let strip = if self.strip == DRY { DRY } else { RIB };
        let mut last: Option<[u32; 2]> = None;
        for segment in 0..=segments {
            let share = segment as f32 / segments as f32;
            let (at, ahead) = self.spine(share);
            let normal = across.cross(ahead).normalize_or(Vec3::Z);
            let normal = if normal.z < 0.0 { -normal } else { normal };
            let half = 0.022 * (1.0 - share * 0.8);
            let next = [-1.0_f32, 1.0].map(|side| {
                let offset = at + across * side * half;
                self.vertex(models, offset, normal, share, strip_uv(strip, share, side))
            });
            if let Some(last) = last {
                models.quad([last[0], last[1], next[1], next[0]]);
            }
            last = Some(next);
        }
    }

    fn leaflet(
        &self,
        models: &mut Models,
        shape: &Shape,
        share: f32,
        side: f32,
        random: &mut Random,
    ) {
        let (base, ahead) = self.spine(share);
        let across = self.across() * side;
        let bell = 1.0 - (share * 1.7 - 0.85).powi(2) * 0.62;
        let length = 0.37 * self.length * bell * random.between(0.85, 1.12);
        let spread = 1.12 - 0.72 * share + random.between(-0.16, 0.16);
        let lifted = self.across().cross(ahead).normalize_or(Vec3::Z);
        let lifted = if lifted.z < 0.0 { -lifted } else { lifted };
        let direction =
            (ahead * spread.cos() + across * spread.sin() + lifted * random.between(0.0, 0.22))
                .normalize_or(across);
        let hang = (self.hang + random.between(-0.14, 0.2)).max(0.0);
        let point = |along: f32| {
            base + direction * length * along - Vec3::Z * length * hang * along * along
        };
        let width = shape.leaflet_width * random.between(0.8, 1.15) * 0.5;
        let wide = direction.cross(lifted).normalize_or(ahead) * width;
        let normal = wide.cross(direction).normalize_or(Vec3::Z);
        let normal = if normal.z < 0.0 { -normal } else { normal };
        let normal = (normal + across * 0.25).normalize_or(Vec3::Z);
        let strip = if self.strip == DRY {
            DRY
        } else if random.between(0.0, 1.0) < 0.05 {
            (self.strip + 1) % 4
        } else {
            self.strip
        };
        let corner = |models: &mut Models, at: Vec3, along: f32, across: f32| {
            self.vertex(models, at, normal, share, strip_uv(strip, along, across))
        };
        let start = point(0.0);
        if shape.is_bent {
            let middle = point(0.52);
            let low = [
                corner(models, start - wide * 0.45, 0.0, -0.45),
                corner(models, start + wide * 0.45, 0.0, 0.45),
            ];
            let waist = [
                corner(models, middle - wide, 0.52, -1.0),
                corner(models, middle + wide, 0.52, 1.0),
            ];
            let tip = corner(models, point(1.0), 1.0, 0.0);
            models.quad([low[0], low[1], waist[1], waist[0]]);
            models.indices.extend([waist[0], waist[1], tip]);
        } else {
            let middle = point(0.45);
            let first = corner(models, start, 0.0, 0.0);
            let left = corner(models, middle - wide, 0.45, -1.0);
            let tip = corner(models, point(1.0), 1.0, 0.0);
            let right = corner(models, middle + wide, 0.45, 1.0);
            models.quad([first, right, tip, left]);
        }
    }

    fn grow(&self, models: &mut Models, shape: &Shape, random: &mut Random) {
        self.rib(models, shape.spine);
        for side in [-1.0_f32, 1.0] {
            for index in 0..shape.leaflets {
                let jitter = random.between(-0.3, 0.3);
                let share = 0.1 + 0.89 * (index as f32 + 0.5 + jitter) / shape.leaflets as f32;
                let is_torn = random.between(0.0, 1.0) < 0.06;
                if !(shape.is_bent && is_torn) {
                    self.leaflet(models, shape, share.min(0.99), side, random);
                }
            }
        }
    }
}

fn trunk(models: &mut Models, shape: &Shape, lean: Vec3) -> Vec3 {
    let path: Vec<(Vec3, f32)> = (0..=shape.joints)
        .map(|joint| {
            let along = (joint as f32 / shape.joints as f32).powf(1.35);
            let center = Vec3::Z * CROWN_HEIGHT * along + lean * along.powf(1.7);
            let bole = (1.0 - along * 3.4).max(0.0).powi(2) * 0.09;
            let ridge = if shape.sides > 8 && joint % 2 == 1 {
                0.004
            } else {
                0.0
            };
            (center, 0.062 - 0.019 * along + bole + ridge)
        })
        .collect();
    models.tube(&path, shape.sides, 1.0);
    path[path.len() - 1].0
}

fn ball(models: &mut Models, center: Vec3, size: (f32, f32), strip: usize, sides: u32) {
    let rings = sides / 2 + 1;
    let mut last = Vec::new();
    for ring in 0..=rings {
        let turn = TAU / 2.0 * ring as f32 / rings as f32;
        let (flat, height) = (turn.sin(), -turn.cos());
        let row: Vec<u32> = (0..=sides)
            .map(|side| {
                let (sin, cos) = (TAU * side as f32 / sides as f32).sin_cos();
                let normal = vec3(cos * flat, sin * flat, height);
                let offset = vec3(normal.x * size.0, normal.y * size.0, height * size.1);
                let uv = strip_uv(strip, side as f32 / sides as f32, height);
                let point = Point { center, offset };
                models.vertex(point, SOLID, 0.85, normal, TRUNK_TOP_SWAY, uv)
            })
            .collect();
        if ring > 0 {
            for side in 0..sides as usize {
                models.quad([last[side], last[side + 1], row[side + 1], row[side]]);
            }
        }
        last = row;
    }
}

fn heart(models: &mut Models, shape: &Shape, top: Vec3, random: &mut Random) {
    ball(
        models,
        top + Vec3::Z * 0.02,
        (0.085, 0.17),
        FIBRE,
        shape.sides,
    );
    for nut in 0..shape.nuts {
        let angle = GOLDEN_ANGLE * nut as f32 + random.between(-0.3, 0.3);
        let reach = 0.09 + 0.02 * (nut % 2) as f32;
        let center = top
            + vec3(
                angle.cos() * reach,
                angle.sin() * reach,
                -0.07 - 0.05 * (nut % 3) as f32,
            );
        ball(models, center, (0.048, 0.064), HUSK, 7);
    }
}

pub fn palm(models: &mut Models, variant: u64, detail: Detail) {
    let shape = Shape::of(detail);
    let mut random = Random::new(variant * 733 + 31);
    let lean = random.between(0.1, 0.4);
    let toward = random.between(0.0, TAU);
    let lean = vec3(toward.cos(), toward.sin(), 0.0) * lean;
    let top = trunk(models, &shape, lean);
    let turn = random.between(0.0, TAU);
    let wind = random.between(0.0, TAU);
    for index in 0..shape.fronds {
        let age = index as f32 / (shape.fronds - 1) as f32;
        let mut heading = turn + GOLDEN_ANGLE * index as f32;
        heading += (wind - heading).sin() * 0.22;
        let rise = 1.34 - 1.6 * age + random.between(-0.14, 0.14);
        let frond = Frond {
            top: top + Vec3::Z * (0.1 - 0.16 * age),
            heading,
            rise,
            bend: 1.25 + 0.3 * age + random.between(-0.2, 0.3),
            length: random.between(1.12, 1.32) * if age < 0.14 { 0.5 } else { 1.0 },
            hang: 0.18 + 0.62 * age,
            shade: 1.0 - 0.28 * age,
            strip: match age {
                age if age < 0.14 => 3,
                age if age < 0.4 => 2,
                age if age < 0.75 => 0,
                _ => 1,
            },
        };
        frond.grow(models, &shape, &mut random);
    }
    for index in 0..shape.dry {
        let frond = Frond {
            top: top - Vec3::Z * 0.1,
            heading: turn + 1.7 * index as f32 + random.between(-0.4, 0.4),
            rise: random.between(-1.15, -0.85),
            bend: random.between(0.35, 0.55),
            length: random.between(0.7, 0.95),
            hang: 1.0,
            shade: 0.8,
            strip: DRY,
        };
        frond.grow(models, &shape, &mut random);
    }
    if shape.sides >= 5 {
        heart(models, &shape, top, &mut random);
    }
}
