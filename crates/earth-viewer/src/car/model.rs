use std::f32::consts::TAU;

use glam::Vec3;

use super::shapes::{Paint, Shape};
use crate::layers::car::material;

const AXLE_Y: f32 = 1.275;
const WHEEL_RADIUS: f32 = 0.31;
const ARCH_RADIUS: f32 = 0.39;
const SLICES: usize = 80;
const REAR_Y: f32 = -1.95;
const FRONT_Y: f32 = 1.95;
pub const HOOD_FROM_Y: f32 = 0.82;

const BODY: Paint = Paint {
    color: Vec3::new(0.045, 0.16, 0.40),
    material: material::PAINT,
};
const GLASS: Paint = Paint {
    color: Vec3::new(0.03, 0.045, 0.055),
    material: material::GLASS,
};
pub const TRIM: Paint = Paint {
    color: Vec3::new(0.028, 0.028, 0.030),
    material: material::TRIM,
};
const HEADLIGHT: Paint = Paint {
    color: Vec3::new(0.75, 0.78, 0.80),
    material: material::HEADLIGHT,
};
const TAIL: Paint = Paint {
    color: Vec3::new(0.35, 0.012, 0.008),
    material: material::TAIL,
};
const REVERSING: Paint = Paint {
    color: Vec3::new(0.6, 0.6, 0.58),
    material: material::REVERSING,
};

#[derive(Clone, Copy)]
struct Station {
    y: f32,
    bottom: f32,
    belt: f32,
    half_width: f32,
}

fn curve(y: f32, points: &[(f32, f32)]) -> f32 {
    let after = points.iter().position(|(at, _)| *at >= y);
    match after {
        None => points[points.len() - 1].1,
        Some(0) => points[0].1,
        Some(index) => {
            let ((a, low), (b, high)) = (points[index - 1], points[index]);
            low + (high - low) * (y - a) / (b - a)
        }
    }
}

fn station(y: f32) -> Station {
    let base = curve(
        y,
        &[(REAR_Y, 0.40), (-1.75, 0.27), (1.75, 0.24), (FRONT_Y, 0.36)],
    );
    let arch = [-AXLE_Y, AXLE_Y]
        .into_iter()
        .map(|axle| y - axle)
        .filter(|offset| offset.abs() < ARCH_RADIUS)
        .map(|offset| WHEEL_RADIUS + (ARCH_RADIUS.powi(2) - offset * offset).sqrt())
        .fold(base, f32::max);
    Station {
        y,
        bottom: arch,
        belt: curve(
            y,
            &[
                (REAR_Y, 0.94),
                (-1.82, 1.02),
                (0.75, 0.97),
                (1.3, 0.93),
                (1.75, 0.82),
                (FRONT_Y, 0.64),
            ],
        ),
        half_width: curve(
            y,
            &[
                (REAR_Y, 0.76),
                (-1.7, 0.84),
                (-0.6, 0.86),
                (1.0, 0.85),
                (1.65, 0.81),
                (FRONT_Y, 0.70),
            ],
        ),
    }
}

fn section(station: Station) -> [Vec3; 8] {
    let Station {
        y,
        bottom,
        belt,
        half_width,
    } = station;
    let shoulder = belt - 0.09;
    let sill = (bottom + 0.1).min(shoulder);
    [
        Vec3::new(-half_width + 0.07, y, bottom),
        Vec3::new(-half_width, y, sill),
        Vec3::new(-half_width - 0.012, y, shoulder),
        Vec3::new(-half_width + 0.1, y, belt),
        Vec3::new(half_width - 0.1, y, belt),
        Vec3::new(half_width + 0.012, y, shoulder),
        Vec3::new(half_width, y, sill),
        Vec3::new(half_width - 0.07, y, bottom),
    ]
}

fn lower_body(shell: &mut Shape, hood: &mut Shape) {
    let y_at = |slice: usize| REAR_Y + (FRONT_Y - REAR_Y) * slice as f32 / SLICES as f32;
    for slice in 0..SLICES {
        let [a, b] = [y_at(slice), y_at(slice + 1)].map(|y| section(station(y)));
        for side in 0..7 {
            let target = if side == 3 && a[0].y >= HOOD_FROM_Y - 0.05 {
                &mut *hood
            } else {
                &mut *shell
            };
            let paint = if side == 0 || side == 6 { TRIM } else { BODY };
            target.quad([a[side], b[side], b[side + 1], a[side + 1]], paint);
        }
    }
    for (y, facing) in [(REAR_Y, -1.0), (FRONT_Y, 1.0)] {
        let ring = section(station(y));
        for index in 1..7 {
            let [a, b] = [ring[index], ring[index + 1]];
            let corners = if facing > 0.0 {
                [ring[0], a, b]
            } else {
                [ring[0], b, a]
            };
            shell.triangle(corners, BODY);
        }
    }
}

fn greenhouse(shell: &mut Shape) {
    let belt = |y: f32| Vec3::new(station(y).half_width - 0.1, y, station(y).belt - 0.005);
    let base = [belt(0.82), belt(-0.15), belt(-1.1), belt(-1.86)];
    let roof = [
        Vec3::new(0.64, 0.14, 1.45),
        Vec3::new(0.65, -0.2, 1.49),
        Vec3::new(0.65, -1.05, 1.48),
        Vec3::new(0.62, -1.56, 1.42),
    ];
    let left = |point: Vec3| Vec3::new(-point.x, point.y, point.z);
    shell.quad([left(base[0]), base[0], roof[0], left(roof[0])], GLASS);
    shell.quad([base[3], left(base[3]), left(roof[3]), roof[3]], GLASS);
    for index in 0..3 {
        let [a, b] = [roof[index], roof[index + 1]];
        shell.quad([left(a), a, b, left(b)], BODY);
        for mirrored in [false, true] {
            let side = |point: Vec3| if mirrored { left(point) } else { point };
            let corners = [base[index], base[index + 1], b, a].map(side);
            shell.quad(corners, GLASS);
        }
    }
    for mirrored in [false, true] {
        let side = |point: Vec3| if mirrored { left(point) } else { point };
        let out = |point: Vec3| side(point) + Vec3::X * if mirrored { -0.006 } else { 0.006 };
        for (from, to, radius) in [
            (base[0], roof[0], 0.035),
            (base[1], roof[1], 0.03),
            (base[2], roof[2], 0.045),
            (base[3], roof[3], 0.06),
        ] {
            shell.tube(out(from), out(to), radius, BODY);
        }
        for pair in roof.windows(2) {
            shell.tube(out(pair[0]), out(pair[1]), 0.035, BODY);
        }
        shell.cuboid(
            side(Vec3::new(0.82, 0.68, 0.96)).min(side(Vec3::new(1.0, 0.78, 1.09))),
            side(Vec3::new(0.82, 0.68, 0.96)).max(side(Vec3::new(1.0, 0.78, 1.09))),
            BODY,
        );
    }
}

fn lamps(shell: &mut Shape) {
    for x in [-0.52_f32, 0.52] {
        shell.cuboid(
            Vec3::new(x - 0.15, FRONT_Y - 0.03, 0.50),
            Vec3::new(x + 0.15, FRONT_Y + 0.012, 0.61),
            HEADLIGHT,
        );
    }
    for x in [-0.6_f32, 0.6] {
        shell.cuboid(
            Vec3::new(x - 0.11, REAR_Y - 0.015, 0.72),
            Vec3::new(x + 0.11, REAR_Y + 0.03, 0.91),
            TAIL,
        );
        shell.cuboid(
            Vec3::new(x - 0.07, REAR_Y - 0.02, 0.64),
            Vec3::new(x + 0.07, REAR_Y + 0.02, 0.70),
            REVERSING,
        );
    }
    shell.cuboid(
        Vec3::new(-0.72, REAR_Y - 0.05, 0.38),
        Vec3::new(0.72, REAR_Y + 0.05, 0.60),
        TRIM,
    );
    shell.cuboid(
        Vec3::new(-0.66, FRONT_Y - 0.05, 0.30),
        Vec3::new(0.66, FRONT_Y + 0.03, 0.47),
        TRIM,
    );
}

pub fn body() -> (Shape, Shape) {
    let (mut shell, mut hood) = (Shape::default(), Shape::default());
    lower_body(&mut shell, &mut hood);
    greenhouse(&mut shell);
    lamps(&mut shell);
    (shell, hood)
}

pub fn wheel() -> Shape {
    const SIDES: usize = 24;
    const HALF_WIDTH: f32 = 0.1;
    let tyre = Paint {
        color: Vec3::new(0.012, 0.012, 0.013),
        material: material::TRIM,
    };
    let metal = Paint {
        color: Vec3::new(0.42, 0.43, 0.45),
        material: material::METAL,
    };
    let mut shape = Shape::default();
    let rim = |side: usize, radius: f32, x: f32| {
        let angle = side as f32 / SIDES as f32 * TAU;
        Vec3::new(x, angle.cos() * radius, angle.sin() * radius)
    };
    for side in 0..SIDES {
        let next = side + 1;
        shape.quad(
            [
                rim(side, WHEEL_RADIUS, -HALF_WIDTH),
                rim(next, WHEEL_RADIUS, -HALF_WIDTH),
                rim(next, WHEEL_RADIUS, HALF_WIDTH),
                rim(side, WHEEL_RADIUS, HALF_WIDTH),
            ],
            tyre,
        );
        for x in [-HALF_WIDTH, HALF_WIDTH] {
            shape.quad(
                [
                    rim(side, WHEEL_RADIUS, x),
                    rim(next, WHEEL_RADIUS, x),
                    rim(next, 0.21, x),
                    rim(side, 0.21, x),
                ],
                tyre,
            );
            let recess = x * 0.8;
            shape.triangle(
                [
                    Vec3::new(recess, 0.0, 0.0),
                    rim(side, 0.21, recess),
                    rim(next, 0.21, recess),
                ],
                TRIM,
            );
        }
    }
    for spoke in 0..5 {
        let angle = spoke as f32 / 5.0 * TAU;
        let out = Vec3::new(0.0, angle.cos(), angle.sin());
        for x in [-HALF_WIDTH * 0.9, HALF_WIDTH * 0.9] {
            let hub = Vec3::new(x, 0.0, 0.0);
            shape.tube(hub, hub + out * 0.205, 0.022, metal);
        }
    }
    for x in [-HALF_WIDTH * 0.9, HALF_WIDTH * 0.9] {
        shape.tube(
            Vec3::new(x * 0.9, 0.0, 0.0),
            Vec3::new(x * 1.12, 0.0, 0.0),
            0.055,
            metal,
        );
    }
    shape
}
