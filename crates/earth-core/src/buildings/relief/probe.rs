use std::sync::Arc;

use glam::{DVec3, Vec3};

use super::walls::WallSet;

pub const PROBE_CELLS: usize = 256;
const CELL_M: f32 = 2.0;
const LIFT_M: f32 = 64.0;
const INWARD_M: [f32; 3] = [0.3, 2.3, 4.3];
const BARE: [[f32; 3]; 4] = [
    [0.52, 0.49, 0.43],
    [0.34, 0.33, 0.31],
    [0.47, 0.34, 0.22],
    [0.58, 0.56, 0.52],
];

pub struct Probe {
    pub origin: DVec3,
    pub east: Vec3,
    pub north: Vec3,
    pub texels: Vec<[u8; 4]>,
}

fn srgb_to_linear(value: u8) -> f32 {
    (f32::from(value) / 255.0).powf(2.2)
}

impl Probe {
    pub fn around(sets: &[Arc<WallSet>], eye: DVec3) -> Self {
        let up = eye.normalize().as_vec3();
        let east = Vec3::Z.cross(up).try_normalize().unwrap_or(Vec3::X);
        let north = up.cross(east);
        let mut texels = vec![[0_u8; 4]; PROBE_CELLS * PROBE_CELLS];
        let half = PROBE_CELLS as f32 / 2.0;
        for set in sets {
            let offset = (set.center - eye).as_vec3();
            for wall in &set.walls {
                let start = wall.origin + offset;
                if start.length() > half * CELL_M * 1.5 {
                    continue;
                }
                let paint = if wall.color[3] > 0 {
                    [0, 1, 2].map(|channel| srgb_to_linear(wall.color[channel]))
                } else {
                    BARE[(wall.id % 4) as usize]
                };
                let paint = paint.map(|channel| (channel.clamp(0.0, 1.0) * 255.0) as u8);
                let length = wall.span[1] - wall.span[0];
                let steps = (length / 1.5).ceil().max(1.0) as u32;
                for step in 0..=steps {
                    let share = step as f32 / steps as f32;
                    let top = wall.tops[0] + (wall.tops[1] - wall.tops[0]) * share;
                    let along = wall.span[0] + length * share;
                    for inward in INWARD_M {
                        let point = wall.point(along, top, inward) + offset;
                        let column = (point.dot(east) / CELL_M + half).floor();
                        let row = (point.dot(north) / CELL_M + half).floor();
                        let limit = PROBE_CELLS as f32;
                        if !(0.0..limit).contains(&column) || !(0.0..limit).contains(&row) {
                            continue;
                        }
                        let height = (point.dot(up) + LIFT_M).clamp(1.0, 255.0) as u8;
                        let texel = &mut texels[row as usize * PROBE_CELLS + column as usize];
                        if height > texel[3] {
                            *texel = [paint[0], paint[1], paint[2], height];
                        }
                    }
                }
            }
        }
        Self {
            origin: eye,
            east,
            north,
            texels,
        }
    }
}
