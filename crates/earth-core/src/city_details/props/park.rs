use std::f64::consts::TAU;

use glam::DVec2;

use super::super::builder::{Builder, Color, GRAIN, TILED, WORN};
use super::block;
use super::lathe::{ball, tube, turned};

const BRICK: Color = [0.15, 0.062, 0.035];
const BRICK_JOINT: Color = [0.075, 0.035, 0.022];
const OPENING: Color = [0.012, 0.010, 0.009];
const STONE: Color = [0.52, 0.51, 0.46];
const BLUE_BAND: Color = [0.022, 0.060, 0.17];
const GLAZE: Color = [0.050, 0.095, 0.095];
const RIBBON: Color = [0.125, 0.185, 0.175];
const RIBBON_PALE: Color = [0.22, 0.28, 0.26];
const BEAST: Color = [0.035, 0.050, 0.045];

const SHAFT_FOOT_M: f64 = 6.2;
const SHAFT_TOP_M: f64 = 27.2;

fn shaft_radius(height: f64) -> f64 {
    1.05 - 0.2 * (height - SHAFT_FOOT_M) / (SHAFT_TOP_M - SHAFT_FOOT_M)
}

fn ribbon(builder: &mut Builder, start: f64, turns: f64, swing: f64, width: f64, color: Color) {
    let steps = 60;
    let place = |step: usize| {
        let share = step as f64 / steps as f64;
        let height = SHAFT_FOOT_M + (SHAFT_TOP_M - SHAFT_FOOT_M) * share;
        let angle = start + share * turns * TAU + (share * 27.0 + start * 3.0).sin() * swing;
        let spot = DVec2::from_angle(angle) * (shaft_radius(height) + width * 0.55);
        [spot.x, spot.y, height]
    };
    for step in 0..steps {
        let size = |step: usize| width * (0.75 + 0.4 * (step as f64 * 0.37 + start).sin().abs());
        tube(
            builder,
            [place(step), place(step + 1)],
            [size(step), size(step + 1)],
            7,
            color,
            WORN,
        );
    }
}

fn beasts(builder: &mut Builder, height: f64, reach: f64, turn: f64) {
    for index in 0..4 {
        let angle = turn + TAU * f64::from(index) / 4.0;
        let out = DVec2::from_angle(angle);
        let along = |distance: f64, up: f64| {
            let spot = out * distance;
            [spot.x, spot.y, height + up]
        };
        tube(
            builder,
            [along(1.0, 0.0), along(reach - 0.55, 0.08)],
            [0.26, 0.17],
            8,
            BEAST,
            WORN,
        );
        tube(
            builder,
            [along(reach - 0.55, 0.08), along(reach, 0.36)],
            [0.17, 0.12],
            8,
            BEAST,
            WORN,
        );
        ball(builder, along(reach + 0.06, 0.42), 0.2, 8, BEAST, GRAIN);
        tube(
            builder,
            [along(reach + 0.1, 0.42), along(reach + 0.45, 0.28)],
            [0.1, 0.04],
            6,
            BEAST,
            WORN,
        );
    }
}

fn bulb(builder: &mut Builder) {
    let profile = [
        [0.9, 27.2],
        [1.45, 27.95],
        [1.55, 28.9],
        [1.2, 30.2],
        [0.55, 31.3],
        [0.06, 31.95],
    ];
    turned(builder, DVec2::ZERO, &profile, 18, GLAZE, WORN);
    let rows = [
        (27.8, 1.36, 13),
        (28.5, 1.53, 14),
        (29.2, 1.48, 13),
        (29.9, 1.28, 11),
        (30.55, 0.98, 9),
        (31.2, 0.6, 7),
    ];
    for (row, (height, radius, scales)) in rows.into_iter().enumerate() {
        for scale in 0..scales {
            let angle = TAU * (f64::from(scale) + 0.5 * (row % 2) as f64) / f64::from(scales);
            let out = DVec2::from_angle(angle);
            let base = out * (radius - 0.1);
            let tip = out * (radius + 0.14);
            tube(
                builder,
                [[base.x, base.y, height - 0.2], [tip.x, tip.y, height + 0.4]],
                [0.3, 0.05],
                6,
                if scale % 3 == 0 { RIBBON_PALE } else { RIBBON },
                WORN,
            );
        }
    }
}

pub(super) fn crystal_column(builder: &mut Builder) {
    block(builder, [0.0, 0.0], [7.0, 7.0], [-0.1, 0.3], STONE);
    block(builder, [0.0, 0.0], [6.4, 6.4], [0.3, 4.1], BRICK);
    block(builder, [0.0, 0.0], [6.7, 6.7], [4.1, 4.3], BRICK_JOINT);
    for side in [-1.0, 1.0] {
        block(
            builder,
            [0.0, side * 3.21],
            [1.4, 0.04],
            [0.3, 2.6],
            OPENING,
        );
        block(
            builder,
            [side * 3.21, 0.0],
            [0.04, 1.4],
            [0.3, 2.6],
            OPENING,
        );
    }
    for row in 1..13 {
        let height = 0.3 + f64::from(row) * 0.29;
        block(
            builder,
            [0.0, 0.0],
            [6.42, 6.42],
            [height, height + 0.02],
            BRICK_JOINT,
        );
    }
    let foot = [[1.85, 4.3], [1.75, 4.7], [1.4, 4.9]];
    turned(builder, DVec2::ZERO, &foot, 20, STONE, WORN);
    let band = [[1.45, 4.9], [1.55, 5.1], [1.55, 5.45], [1.4, 5.6]];
    turned(builder, DVec2::ZERO, &band, 20, BLUE_BAND, TILED);
    let collar = [[1.4, 5.6], [1.5, 5.75], [1.5, 6.15], [1.05, 6.3]];
    turned(builder, DVec2::ZERO, &collar, 20, STONE, WORN);
    let shaft = [
        [shaft_radius(SHAFT_FOOT_M), SHAFT_FOOT_M],
        [shaft_radius(SHAFT_TOP_M), SHAFT_TOP_M],
    ];
    turned(builder, DVec2::ZERO, &shaft, 20, GLAZE, WORN);
    for index in 0..3 {
        let start = TAU * f64::from(index) / 3.0;
        ribbon(builder, start, 1.7, 0.45, 0.2, RIBBON);
        ribbon(builder, start + 1.0, -1.15, 0.8, 0.14, RIBBON_PALE);
    }
    for height in [SHAFT_FOOT_M + 0.15, 23.2, SHAFT_TOP_M - 0.3] {
        let radius = shaft_radius(height);
        let ring = [
            [radius, height - 0.3],
            [radius + 0.42, height],
            [radius, height + 0.3],
        ];
        turned(builder, DVec2::ZERO, &ring, 20, STONE, WORN);
    }
    beasts(builder, 5.9, 3.1, TAU / 8.0);
    beasts(builder, 23.2, 2.6, 0.0);
    bulb(builder);
}
