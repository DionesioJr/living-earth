use bytemuck::{Pod, Zeroable};
use earth_core::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M, SEMI_MINOR_AXIS_M};
use glam::{DVec3, Vec3, Vec4};

use super::CloudDetail;

pub const NOISE_REPEAT_M: f64 = 480_000.0;
const PHASE_PERIODS_S: [f64; 3] = [2_400.0, 3_600.0, 3_600.0];
const NEAR_SHADE_REACH_M: f64 = 60_000.0;
const FAR_SHADE_REACH_M: f64 = 1_500_000.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Uniform {
    pub eye: Vec4,
    pub origin: Vec4,
    pub bounds: Vec4,
    pub world: Vec4,
    pub quality: Vec4,
    pub shade: ShadeUniform,
    pub flow: [Vec4; 3],
    pub shift: [Vec4; 6],
    pub frame: Vec4,
    pub image: Vec4,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct ShadeUniform {
    pub east: Vec4,
    pub north: Vec4,
    pub up: Vec4,
    pub sun: Vec4,
    pub offset: Vec4,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phase {
    pub elapsed_s: f64,
    pub weight: f64,
    pub cycle: i64,
}

pub fn phases(seconds: f64, period: f64) -> [Phase; 2] {
    [0.0, 0.5].map(|offset| {
        let turns = seconds / period + offset;
        let cycle = turns.floor();
        let elapsed_s = (turns - cycle - 0.5) * period;
        Phase {
            elapsed_s,
            weight: 1.0 - (2.0 * elapsed_s / period).abs(),
            cycle: cycle as i64,
        }
    })
}

fn scatter(layer: usize, phase: usize, cycle: i64) -> Vec4 {
    let mut state = (cycle as u64)
        .wrapping_mul(6)
        .wrapping_add((layer * 2 + phase) as u64);
    let mut next = || {
        state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
        ((state >> 40) as f64 / (1_u64 << 24) as f64 * NOISE_REPEAT_M) as f32
    };
    Vec4::new(next(), next(), next(), 0.0)
}

impl Uniform {
    pub fn drift(&mut self, seconds: f64) {
        for (layer, period) in PHASE_PERIODS_S.into_iter().enumerate() {
            let [first, second] = phases(seconds, period);
            self.flow[layer] = Vec4::new(
                first.elapsed_s as f32,
                second.elapsed_s as f32,
                second.weight as f32,
                0.0,
            );
            self.shift[layer * 2] = scatter(layer, 0, first.cycle);
            self.shift[layer * 2 + 1] = scatter(layer, 1, second.cycle);
        }
    }
}

pub fn quality(detail: CloudDetail) -> Vec4 {
    match detail {
        CloudDetail::Simple => Vec4::new(0.55, 2.0, 0.0, 4.0),
        CloudDetail::Normal => Vec4::new(0.75, 2.0, 1.0, 3.0),
        CloudDetail::Complete => Vec4::new(1.0, 3.0, 1.0, 2.0),
    }
}

pub fn eye_point(eye: DVec3) -> Vec4 {
    let round = eye * DVec3::new(1.0, 1.0, SEMI_MAJOR_AXIS_M / SEMI_MINOR_AXIS_M);
    round
        .as_vec3()
        .extend((round.length() - SEMI_MAJOR_AXIS_M) as f32)
}

pub fn noise_origin(eye: DVec3) -> Vec3 {
    eye.rem_euclid(DVec3::splat(NOISE_REPEAT_M)).as_vec3()
}

pub fn shade(eye: DVec3, sun: DVec3, uses_real_sun: bool, sea_level: f64) -> ShadeUniform {
    let place = Geodetic::from_ecef(eye);
    let frame = place.enu_frame();
    let up = place.up();
    let daylight = ((sun.dot(up) - 0.02) / 0.18).clamp(0.0, 1.0);
    let strength = if uses_real_sun { daylight } else { 0.0 };
    let reach = (place.height_m * 4.0).clamp(NEAR_SHADE_REACH_M, FAR_SHADE_REACH_M);
    ShadeUniform {
        east: frame.east.as_vec3().extend(reach as f32),
        north: frame.north.as_vec3().extend(place.height_m as f32),
        up: up.as_vec3().extend(strength as f32),
        sun: sun.as_vec3().extend(sea_level as f32),
        offset: Vec4::ZERO,
    }
}
