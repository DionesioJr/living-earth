use std::f64::consts::TAU;

use glam::{DVec2, DVec3};

use super::super::builder::{Builder, Color, GRAIN, WORN};
use super::block;
use super::lathe::{ball, tube, turned};

const BASE_STONE: Color = [0.055, 0.052, 0.050];
const DARK_WOOD: Color = [0.035, 0.022, 0.018];
const GREEN_BODY: Color = [0.012, 0.095, 0.068];
const BROWN_BODY: Color = [0.075, 0.040, 0.022];
const SKIN: Color = [0.52, 0.49, 0.40];
const ROPE: Color = [0.50, 0.45, 0.32];
const CLAY: Color = [0.19, 0.062, 0.035];
const STONE: Color = [0.36, 0.36, 0.34];
const STONE_SHADE: Color = [0.27, 0.27, 0.26];

fn drum(
    builder: &mut Builder,
    centre: [f64; 3],
    axis: [f64; 3],
    [radius, length]: [f64; 2],
    body: Color,
) {
    let middle = DVec3::from_array(centre);
    let axis = DVec3::from_array(axis).normalize();
    let ends = [-0.5, 0.5].map(|share| (middle + axis * length * share).to_array());
    tube(builder, ends, [radius, radius], 18, body, WORN);
    for share in [-0.52, 0.52] {
        let face = middle + axis * length * share;
        let inner = middle + axis * length * (share * 0.97);
        tube(
            builder,
            [inner.to_array(), face.to_array()],
            [radius * 0.96, radius * 0.93],
            18,
            SKIN,
            GRAIN,
        );
    }
    let side = axis.any_orthonormal_vector();
    let other = axis.cross(side);
    let rim = |index: u32, share: f64| {
        let angle = TAU * f64::from(index) / 14.0;
        let out = (side * angle.cos() + other * angle.sin()) * (radius + 0.012);
        (middle + out + axis * length * share).to_array()
    };
    for index in 0..14 {
        let (near, far) = if index % 2 == 0 {
            (-0.45, 0.45)
        } else {
            (0.45, -0.45)
        };
        tube(
            builder,
            [rim(index, near), rim(index + 1, far)],
            [0.012, 0.012],
            4,
            ROPE,
            WORN,
        );
    }
}

fn man(builder: &mut Builder, feet: f64) {
    for side in [-0.11, 0.11] {
        block(
            builder,
            [side, 0.05],
            [0.11, 0.25],
            [feet, feet + 0.08],
            STONE_SHADE,
        );
        tube(
            builder,
            [[side, 0.0, feet + 0.06], [side * 0.85, 0.0, feet + 0.5]],
            [0.062, 0.075],
            8,
            STONE_SHADE,
            WORN,
        );
        tube(
            builder,
            [
                [side * 0.85, 0.0, feet + 0.5],
                [side * 0.75, -0.01, feet + 0.98],
            ],
            [0.075, 0.10],
            8,
            STONE_SHADE,
            WORN,
        );
    }
    tube(
        builder,
        [[0.0, -0.01, feet + 0.93], [0.0, 0.0, feet + 1.18]],
        [0.17, 0.155],
        12,
        STONE,
        WORN,
    );
    tube(
        builder,
        [[0.0, 0.0, feet + 1.18], [0.0, 0.02, feet + 1.52]],
        [0.155, 0.21],
        12,
        STONE,
        WORN,
    );
    tube(
        builder,
        [[0.0, 0.02, feet + 1.52], [0.0, 0.03, feet + 1.60]],
        [0.21, 0.08],
        12,
        STONE,
        WORN,
    );
    tube(
        builder,
        [[0.0, 0.03, feet + 1.58], [0.0, 0.07, feet + 1.68]],
        [0.055, 0.055],
        8,
        STONE_SHADE,
        WORN,
    );
    ball(builder, [0.0, 0.1, feet + 1.77], 0.12, 12, STONE, WORN);
    for (side, hand) in [(-1.0, [-0.07, 0.30, 1.28]), (1.0, [0.10, 0.32, 1.12])] {
        let shoulder = [side * 0.21, 0.02, feet + 1.5];
        let elbow = [side * 0.30, 0.06, feet + 1.19];
        let palm = [hand[0], hand[1], feet + hand[2]];
        tube(builder, [shoulder, elbow], [0.065, 0.052], 8, STONE, WORN);
        tube(builder, [elbow, palm], [0.052, 0.037], 8, STONE, WORN);
        ball(builder, palm, 0.045, 8, STONE, WORN);
    }
    let bow = |step: u32| {
        let share = f64::from(step) / 12.0;
        let bend = (share * TAU / 2.0).sin() * 0.14 + share * share * 0.12;
        [-0.08 - bend, 0.33, feet + 0.62 + share * 2.05]
    };
    for step in 0..12 {
        tube(
            builder,
            [bow(step), bow(step + 1)],
            [0.016, 0.014],
            6,
            DARK_WOOD,
            WORN,
        );
    }
    tube(
        builder,
        [bow(0), bow(12)],
        [0.004, 0.004],
        3,
        STONE_SHADE,
        WORN,
    );
    ball(
        builder,
        [-0.02, 0.31, feet + 1.14],
        0.095,
        10,
        STONE_SHADE,
        GRAIN,
    );
    tube(
        builder,
        [[0.10, 0.34, feet + 1.12], [-0.14, 0.37, feet + 1.22]],
        [0.008, 0.008],
        4,
        DARK_WOOD,
        WORN,
    );
}

pub(super) fn draw(builder: &mut Builder) {
    block(builder, [0.0, 0.0], [1.3, 1.3], [-0.05, 0.14], BASE_STONE);
    drum(
        builder,
        [0.0, 0.0, 0.42],
        [0.0, 0.0, 1.0],
        [0.28, 0.54],
        DARK_WOOD,
    );
    drum(
        builder,
        [0.02, 0.0, 0.93],
        [0.25, 1.0, 0.18],
        [0.24, 0.42],
        BROWN_BODY,
    );
    drum(
        builder,
        [-0.03, 0.0, 1.37],
        [-0.85, 0.55, -0.2],
        [0.23, 0.46],
        GREEN_BODY,
    );
    drum(
        builder,
        [0.02, 0.0, 1.81],
        [-0.15, 1.0, 0.0],
        [0.23, 0.40],
        BROWN_BODY,
    );
    let pot = [
        [0.12, 2.02],
        [0.31, 2.09],
        [0.35, 2.19],
        [0.27, 2.30],
        [0.14, 2.34],
        [0.0, 2.35],
    ];
    turned(builder, DVec2::ZERO, &pot, 18, CLAY, GRAIN);
    man(builder, 2.34);
}
