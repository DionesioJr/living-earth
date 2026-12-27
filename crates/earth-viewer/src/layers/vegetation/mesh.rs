use std::f32::consts::TAU;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3, vec2, vec3};

pub const WOOD: f32 = 0.0;
pub const LEAF: f32 = 1.0;
pub const SHADOW: f32 = 2.0;
pub const BLOOM: f32 = 3.0;
pub const SOLID: f32 = 4.0;
pub const ASPECT: f32 = 2.2;
const BARK_TILES_PER_UNIT: f32 = 3.5;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ModelVertex {
    pub place: [f32; 4],
    pub offset: [f32; 4],
    pub normal: [f32; 4],
    pub uv: [f32; 2],
}

#[derive(Clone)]
pub struct Part {
    pub indices: Range<u32>,
}

#[derive(Default)]
pub struct Models {
    pub vertices: Vec<ModelVertex>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Copy)]
pub struct Point {
    pub center: Vec3,
    pub offset: Vec3,
}

pub fn at(center: Vec3) -> Point {
    Point {
        center,
        offset: Vec3::ZERO,
    }
}

pub fn model_space(metric: Vec3) -> Vec3 {
    vec3(metric.x, metric.y, metric.z / ASPECT)
}

impl Models {
    pub fn part(&mut self, build: impl FnOnce(&mut Self)) -> Part {
        let first = self.indices.len() as u32;
        build(self);
        Part {
            indices: first..self.indices.len() as u32,
        }
    }

    pub fn vertex(
        &mut self,
        point: Point,
        material: f32,
        shade: f32,
        normal: Vec3,
        sway: f32,
        uv: Vec2,
    ) -> u32 {
        let center = model_space(point.center);
        self.vertices.push(ModelVertex {
            place: center.extend(material).to_array(),
            offset: point.offset.extend(shade).to_array(),
            normal: normal.extend(sway).to_array(),
            uv: uv.to_array(),
        });
        self.vertices.len() as u32 - 1
    }

    pub fn quad(&mut self, [a, b, c, d]: [u32; 4]) {
        self.indices.extend([a, b, c, a, c, d]);
    }

    pub fn tube(&mut self, path: &[(Vec3, f32)], sides: u32, shade: f32) {
        let mut travelled = 0.0;
        let mut last = None;
        let around = (path[0].1 * TAU * BARK_TILES_PER_UNIT).round().max(1.0);
        let mut side = Vec3::ZERO;
        for index in 0..path.len() {
            let (center, radius) = path[index];
            let from = path[index.saturating_sub(1)].0;
            let to = path[(index + 1).min(path.len() - 1)].0;
            let line = (to - from).normalize_or(Vec3::Z);
            side = (side - line * side.dot(line)).normalize_or(line.any_orthonormal_vector());
            let other = line.cross(side);
            if index > 0 {
                travelled += center.distance(path[index - 1].0);
            }
            let height = center.z / ASPECT;
            let first = self.vertices.len() as u32;
            for turn in 0..=sides {
                let (sin, cos) = (TAU * turn as f32 / sides as f32).sin_cos();
                let out = side * cos + other * sin;
                let uv = vec2(
                    turn as f32 / sides as f32 * around,
                    travelled * BARK_TILES_PER_UNIT,
                );
                let point = Point {
                    center,
                    offset: out * radius,
                };
                let dim = shade.max(0.55) * (0.75 + 0.25 * (height * 2.0).min(1.0));
                self.vertex(point, WOOD, dim, out, height.max(0.0).powi(2) * 0.4, uv);
            }
            if let Some(lower) = last {
                for turn in 0..sides {
                    self.quad([
                        lower + turn,
                        lower + turn + 1,
                        first + turn + 1,
                        first + turn,
                    ]);
                }
            }
            last = Some(first);
        }
    }
}

pub fn curve(from: Vec3, bend: Vec3, to: Vec3, radii: (f32, f32), steps: u32) -> Vec<(Vec3, f32)> {
    (0..=steps)
        .map(|step| {
            let t = step as f32 / steps as f32;
            let point = from.lerp(bend, t).lerp(bend.lerp(to, t), t);
            (point, radii.0 + (radii.1 - radii.0) * t)
        })
        .collect()
}
