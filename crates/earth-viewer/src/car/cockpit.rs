use glam::Vec3;

use super::model::TRIM;
use super::shapes::{Paint, Shape};
use crate::layers::car::material;

pub const STEERING_CENTRE: Vec3 = Vec3::new(-0.37, 0.16, 0.80);
pub const SCREEN_Y: f32 = 0.415;

const DASH: Paint = Paint {
    color: Vec3::new(0.045, 0.046, 0.050),
    material: material::CABIN,
};
const SOFT: Paint = Paint {
    color: Vec3::new(0.075, 0.076, 0.082),
    material: material::CABIN,
};
const SCREEN: Paint = Paint {
    color: Vec3::new(0.004, 0.008, 0.012),
    material: material::CABIN,
};
const MIRROR: Paint = Paint {
    color: Vec3::new(0.05, 0.065, 0.08),
    material: material::GLASS,
};
const METAL: Paint = Paint {
    color: Vec3::new(0.25, 0.26, 0.28),
    material: material::METAL,
};

fn both_sides(shape: &mut Shape, build: impl Fn(&mut Shape, f32)) {
    build(shape, -1.0);
    build(shape, 1.0);
}

fn dashboard(shape: &mut Shape) {
    let across = |y: f32, z: f32| [Vec3::new(-0.79, y, z), Vec3::new(0.79, y, z)];
    let profile = [
        across(0.86, 0.93),
        across(0.54, 0.89),
        across(0.47, 0.84),
        across(0.50, 0.70),
        across(0.62, 0.40),
    ];
    for pair in profile.windows(2) {
        let [[a, b], [c, d]] = [pair[0], pair[1]];
        shape.quad([a, b, d, c], DASH);
    }
    shape.cuboid(
        Vec3::new(-0.52, 0.425, 0.89),
        Vec3::new(-0.22, 0.53, 1.02),
        SOFT,
    );
    shape.cuboid(
        Vec3::new(-0.505, SCREEN_Y, 0.92),
        Vec3::new(-0.235, 0.43, 1.008),
        SCREEN,
    );
    shape.cuboid(
        Vec3::new(-0.13, 0.45, 0.72),
        Vec3::new(0.19, 0.50, 0.90),
        SOFT,
    );
    shape.cuboid(
        Vec3::new(-0.10, 0.44, 0.77),
        Vec3::new(0.16, 0.46, 0.87),
        SCREEN,
    );
    for x in [-0.70_f32, -0.02, 0.08, 0.70] {
        shape.cuboid(
            Vec3::new(x - 0.04, 0.455, 0.875),
            Vec3::new(x + 0.04, 0.49, 0.895),
            TRIM,
        );
    }
    shape.tube(Vec3::new(-0.37, 0.50, 0.76), STEERING_CENTRE, 0.035, DASH);
}

fn frame(shape: &mut Shape) {
    both_sides(shape, |shape, side| {
        let at = |x: f32, y: f32, z: f32| Vec3::new(side * x, y, z);
        shape.tube(at(0.77, 0.83, 0.94), at(0.64, 0.13, 1.455), 0.04, DASH);
        shape.tube(at(0.64, 0.13, 1.455), at(0.65, -0.9, 1.48), 0.045, DASH);
        shape.tube(at(0.75, -0.15, 0.95), at(0.65, -0.2, 1.48), 0.045, DASH);
        shape.quad(
            [
                at(0.80, 0.84, 0.955),
                at(0.80, -1.0, 0.985),
                at(0.80, -1.0, 0.30),
                at(0.80, 0.84, 0.30),
            ],
            SOFT,
        );
        shape.tube(at(0.79, 0.82, 0.96), at(0.79, -1.0, 0.99), 0.03, TRIM);
        shape.cuboid(
            at(0.76, -0.2, 0.68).min(at(0.80, 0.4, 0.74)),
            at(0.76, -0.2, 0.68).max(at(0.80, 0.4, 0.74)),
            TRIM,
        );
        let low = at(0.86, 0.72, 0.965).min(at(1.02, 0.80, 1.085));
        let high = at(0.86, 0.72, 0.965).max(at(1.02, 0.80, 1.085));
        shape.cuboid(low, high, TRIM);
        shape.quad(
            [
                at(0.875, 0.719, 0.98),
                at(1.005, 0.719, 0.98),
                at(1.005, 0.719, 1.07),
                at(0.875, 0.719, 1.07),
            ],
            MIRROR,
        );
        shape.tube(at(0.80, 0.77, 0.97), at(0.88, 0.77, 1.0), 0.02, TRIM);
    });
    shape.tube(
        Vec3::new(-0.64, 0.13, 1.455),
        Vec3::new(0.64, 0.13, 1.455),
        0.04,
        DASH,
    );
    shape.quad(
        [
            Vec3::new(-0.64, 0.13, 1.47),
            Vec3::new(0.64, 0.13, 1.47),
            Vec3::new(0.65, -0.95, 1.49),
            Vec3::new(-0.65, -0.95, 1.49),
        ],
        SOFT,
    );
}

fn rear_view_mirror(shape: &mut Shape) {
    shape.cuboid(
        Vec3::new(-0.085, 0.55, 1.305),
        Vec3::new(0.085, 0.575, 1.365),
        TRIM,
    );
    shape.quad(
        [
            Vec3::new(-0.074, 0.549, 1.314),
            Vec3::new(0.074, 0.549, 1.314),
            Vec3::new(0.074, 0.549, 1.356),
            Vec3::new(-0.074, 0.549, 1.356),
        ],
        MIRROR,
    );
    shape.tube(
        Vec3::new(0.0, 0.56, 1.36),
        Vec3::new(0.0, 0.36, 1.44),
        0.012,
        TRIM,
    );
}

fn floor(shape: &mut Shape) {
    shape.quad(
        [
            Vec3::new(-0.8, -1.0, 0.30),
            Vec3::new(0.8, -1.0, 0.30),
            Vec3::new(0.8, 0.9, 0.30),
            Vec3::new(-0.8, 0.9, 0.30),
        ],
        TRIM,
    );
    shape.cuboid(
        Vec3::new(-0.11, -0.5, 0.30),
        Vec3::new(0.11, 0.5, 0.55),
        SOFT,
    );
    shape.tube(
        Vec3::new(0.0, 0.2, 0.55),
        Vec3::new(0.0, 0.14, 0.72),
        0.018,
        METAL,
    );
    shape.tube(
        Vec3::new(0.0, 0.14, 0.70),
        Vec3::new(0.0, 0.13, 0.75),
        0.035,
        TRIM,
    );
}

fn wipers(shape: &mut Shape) {
    for (from, to) in [(-0.55_f32, -0.05_f32), (0.12, 0.62)] {
        shape.tube(
            Vec3::new(from, 0.875, 0.945),
            Vec3::new(to, 0.85, 0.96),
            0.012,
            TRIM,
        );
    }
}

pub fn interior() -> Shape {
    let mut shape = Shape::default();
    dashboard(&mut shape);
    frame(&mut shape);
    rear_view_mirror(&mut shape);
    floor(&mut shape);
    wipers(&mut shape);
    shape
}

pub fn steering_wheel() -> Shape {
    let grip = Paint {
        color: Vec3::new(0.02, 0.02, 0.022),
        material: material::CABIN,
    };
    let mut shape = Shape::default();
    shape.ring(Vec3::ZERO, 0.18, 0.017, grip);
    for end in [
        Vec3::new(-0.175, 0.0, 0.0),
        Vec3::new(0.175, 0.0, 0.0),
        Vec3::new(0.0, 0.0, -0.175),
    ] {
        shape.tube(Vec3::ZERO, end, 0.014, grip);
    }
    shape.cuboid(
        Vec3::new(-0.06, -0.015, -0.045),
        Vec3::new(0.06, 0.02, 0.04),
        SOFT,
    );
    shape.cuboid(
        Vec3::new(-0.008, -0.022, 0.165),
        Vec3::new(0.008, -0.01, 0.198),
        METAL,
    );
    shape
}
