use std::f32::consts::TAU;

use glam::Vec3;

use crate::layers::car::CarVertex;

#[derive(Clone, Copy)]
pub struct Paint {
    pub color: Vec3,
    pub material: f32,
}

#[derive(Default)]
pub struct Shape {
    pub vertices: Vec<CarVertex>,
}

impl Shape {
    pub fn triangle(&mut self, [a, b, c]: [Vec3; 3], paint: Paint) {
        let normal = (b - a).cross(c - a).normalize_or_zero();
        self.vertices.extend([a, b, c].map(|position| CarVertex {
            position: position.to_array(),
            normal: normal.to_array(),
            color: paint.color.to_array(),
            material: paint.material,
        }));
    }

    pub fn quad(&mut self, [a, b, c, d]: [Vec3; 4], paint: Paint) {
        self.triangle([a, b, c], paint);
        self.triangle([a, c, d], paint);
    }

    pub fn cuboid(&mut self, low: Vec3, high: Vec3, paint: Paint) {
        let at = |x: bool, y: bool, z: bool| {
            Vec3::new(
                if x { high.x } else { low.x },
                if y { high.y } else { low.y },
                if z { high.z } else { low.z },
            )
        };
        let (no, yes) = (false, true);
        for corners in [
            [
                at(no, no, yes),
                at(yes, no, yes),
                at(yes, yes, yes),
                at(no, yes, yes),
            ],
            [
                at(no, no, no),
                at(no, yes, no),
                at(yes, yes, no),
                at(yes, no, no),
            ],
            [
                at(no, no, no),
                at(yes, no, no),
                at(yes, no, yes),
                at(no, no, yes),
            ],
            [
                at(yes, yes, no),
                at(no, yes, no),
                at(no, yes, yes),
                at(yes, yes, yes),
            ],
            [
                at(no, yes, no),
                at(no, no, no),
                at(no, no, yes),
                at(no, yes, yes),
            ],
            [
                at(yes, no, no),
                at(yes, yes, no),
                at(yes, yes, yes),
                at(yes, no, yes),
            ],
        ] {
            self.quad(corners, paint);
        }
    }

    pub fn tube(&mut self, from: Vec3, to: Vec3, radius: f32, paint: Paint) {
        const SIDES: usize = 8;
        let along = (to - from).normalize_or(Vec3::Z);
        let across = along.any_orthonormal_vector();
        let other = along.cross(across);
        let rim = |side: usize| {
            let angle = side as f32 / SIDES as f32 * TAU;
            (across * angle.cos() + other * angle.sin()) * radius
        };
        for side in 0..SIDES {
            let [a, b] = [rim(side), rim(side + 1)];
            self.quad([from + a, from + b, to + b, to + a], paint);
            self.triangle([to, to + a, to + b], paint);
            self.triangle([from, from + b, from + a], paint);
        }
    }

    pub fn ring(&mut self, centre: Vec3, radius: f32, thickness: f32, paint: Paint) {
        const PIECES: usize = 28;
        let at = |piece: usize| {
            let angle = piece as f32 / PIECES as f32 * TAU;
            centre + Vec3::new(angle.cos(), 0.0, angle.sin()) * radius
        };
        for piece in 0..PIECES {
            self.tube(at(piece), at(piece + 1), thickness, paint);
        }
    }
}
