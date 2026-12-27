use glam::DVec2;

use super::super::builder::{Builder, Color, PLAIN, ring};
use super::{
    COOL_GLASS, DARK_IRON, GALVANISED, PropKind, SIGNAL_BODY, STOP_BLUE, at, block, column, glass,
};

const SIGN_RED: Color = [0.42, 0.012, 0.01];
const SIGN_WHITE: Color = [0.72, 0.72, 0.70];
const SIGN_GREEN: Color = [0.012, 0.16, 0.07];
const BIN_GREEN: Color = [0.02, 0.14, 0.06];
const POST_YELLOW: Color = [0.75, 0.52, 0.02];
const HYDRANT_RED: Color = [0.45, 0.02, 0.012];
const PLATE_CENTRE_M: f64 = 2.35;

fn plate(builder: &mut Builder, sides: usize, turn: f64, radius: f64, depth: f64, color: Color) {
    let outline: Vec<DVec2> = (0..sides)
        .map(|side| {
            let angle = turn + side as f64 / sides as f64 * std::f64::consts::TAU;
            DVec2::new(angle.cos(), angle.sin()) * radius
        })
        .collect();
    let point = |corner: DVec2, ahead: f64| at(corner.x, ahead, PLATE_CENTRE_M + corner.y);
    for (index, start) in outline.iter().enumerate() {
        let end = outline[(index + 1) % sides];
        builder.triangle(
            [
                point(DVec2::ZERO, depth),
                point(*start, depth),
                point(end, depth),
            ],
            color,
            PLAIN,
        );
    }
}

fn sign_post(builder: &mut Builder) {
    column(builder, [0.0, 0.0], [0.0, 2.65], 0.04, GALVANISED);
}

fn twin_arm(builder: &mut Builder) {
    column(builder, [0.0, 0.0], [0.0, 9.0], 0.13, GALVANISED);
    for side in [-1.0, 1.0] {
        builder.beam(
            [at(0.0, 0.0, 8.8), at(0.0, side * 1.7, 9.35)],
            0.12,
            0.12,
            GALVANISED,
            PLAIN,
        );
        block(
            builder,
            [0.0, side * 1.95],
            [0.36, 0.7],
            [9.3, 9.5],
            GALVANISED,
        );
        glass(builder, [0.0, side * 1.95], [9.24, 9.3], 0.18, COOL_GLASS);
    }
}

pub fn draw(builder: &mut Builder, kind: PropKind) {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, FRAC_PI_8};
    match kind {
        PropKind::TwinArm => twin_arm(builder),
        PropKind::StopSign => {
            sign_post(builder);
            plate(builder, 8, FRAC_PI_8, 0.45, 0.05, SIGN_WHITE);
            plate(builder, 8, FRAC_PI_8, 0.40, 0.055, SIGN_RED);
        }
        PropKind::GiveWaySign => {
            sign_post(builder);
            plate(builder, 3, -FRAC_PI_2, 0.55, 0.05, SIGN_RED);
            plate(builder, 3, -FRAC_PI_2, 0.33, 0.055, SIGN_WHITE);
        }
        PropKind::SpeedSign => {
            sign_post(builder);
            plate(builder, 16, 0.0, 0.38, 0.05, SIGN_RED);
            plate(builder, 16, 0.0, 0.29, 0.055, SIGN_WHITE);
        }
        PropKind::RoadSign => {
            sign_post(builder);
            plate(builder, 4, FRAC_PI_4, 0.5, 0.05, SIGN_WHITE);
            plate(builder, 4, FRAC_PI_4, 0.44, 0.055, SIGN_GREEN);
        }
        PropKind::SpeedCamera => {
            column(builder, [0.0, 0.0], [0.0, 4.2], 0.07, GALVANISED);
            block(builder, [0.0, 0.0], [0.34, 0.45], [4.2, 4.5], SIGNAL_BODY);
            glass(builder, [0.0, 0.24], [4.28, 4.4], 0.08, COOL_GLASS);
        }
        PropKind::RecyclingBin => {
            for (x, color) in [(-0.55, SIGN_RED), (0.0, BIN_GREEN), (0.55, STOP_BLUE)] {
                block(builder, [x, 0.0], [0.45, 0.45], [-0.03, 1.0], color);
                block(builder, [x, 0.0], [0.5, 0.5], [1.0, 1.08], color);
            }
        }
        PropKind::PostBox => {
            column(builder, [0.0, 0.0], [0.0, 0.8], 0.05, DARK_IRON);
            block(builder, [0.0, 0.0], [0.45, 0.35], [0.8, 1.35], POST_YELLOW);
        }
        PropKind::Bollard => {
            column(builder, [0.0, 0.0], [0.0, 0.75], 0.075, DARK_IRON);
            column(builder, [0.0, 0.0], [0.75, 0.82], 0.095, DARK_IRON);
        }
        PropKind::Hydrant => {
            column(builder, [0.0, 0.0], [0.0, 0.65], 0.13, HYDRANT_RED);
            column(builder, [0.0, 0.0], [0.65, 0.78], 0.16, HYDRANT_RED);
            block(builder, [0.0, 0.0], [0.42, 0.11], [0.4, 0.52], HYDRANT_RED);
        }
        PropKind::BikeRack => {
            for y in [-0.75, 0.0, 0.75] {
                for x in [-0.35, 0.35] {
                    column(builder, [x, y], [0.0, 0.8], 0.025, GALVANISED);
                }
                builder.prism(
                    &ring(DVec2::new(0.0, y), 0.02, 4),
                    at(0.0, 0.0, 0.0),
                    [0.77, 0.8],
                    GALVANISED,
                    PLAIN,
                );
                block(builder, [0.0, y], [0.74, 0.05], [0.77, 0.82], GALVANISED);
            }
        }
        _ => {}
    }
}
