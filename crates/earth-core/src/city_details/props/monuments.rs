use glam::DVec2;

use super::super::builder::{Builder, Color, PLAIN, WEATHERED_METAL, ring};
use super::{PropKind, at, block, column};

const RAIL_WHITE: Color = [0.66, 0.66, 0.62];
const CREAM_STONE: Color = [0.55, 0.49, 0.36];
const GREY_STONE: Color = [0.33, 0.34, 0.31];
const GRANITE: Color = [0.16, 0.20, 0.18];
const BRONZE: Color = [0.055, 0.10, 0.08];
const WHITE_STONE: Color = [0.62, 0.60, 0.55];
const CRAB_METAL: Color = [0.22, 0.09, 0.035];
const WATER: Color = [0.05, 0.16, 0.22];
const FLAG_GREEN: Color = [0.02, 0.22, 0.05];
const POLE: Color = [0.45, 0.46, 0.46];

fn figure(builder: &mut Builder, base: f64, height: f64) {
    let unit = height / 2.0;
    for x in [-0.13, 0.13] {
        block(
            builder,
            [x * unit, 0.0],
            [0.18 * unit, 0.24 * unit],
            [base, base + 0.85 * unit],
            BRONZE,
        );
    }
    block(
        builder,
        [0.0, 0.0],
        [0.52 * unit, 0.34 * unit],
        [base + 0.7 * unit, base + 1.5 * unit],
        BRONZE,
    );
    for x in [-0.34, 0.34] {
        block(
            builder,
            [x * unit, 0.0],
            [0.13 * unit, 0.16 * unit],
            [base + 0.8 * unit, base + 1.48 * unit],
            BRONZE,
        );
    }
    column(
        builder,
        [0.0, 0.0],
        [base + 1.52 * unit, base + 1.92 * unit],
        0.16 * unit,
        BRONZE,
    );
}

fn steps(builder: &mut Builder, sides: &[(f64, f64, Color)]) -> f64 {
    let mut height = 0.0;
    for (width, rise, color) in sides {
        block(
            builder,
            [0.0, 0.0],
            [*width, *width],
            [height, height + rise],
            *color,
        );
        height += rise;
    }
    height
}

fn rio_branco(builder: &mut Builder) {
    let top = steps(
        builder,
        &[
            (3.4, 0.25, GRANITE),
            (2.7, 0.75, GRANITE),
            (2.0, 1.2, CREAM_STONE),
            (1.7, 0.2, WHITE_STONE),
            (1.35, 1.35, CREAM_STONE),
            (1.55, 0.25, WHITE_STONE),
        ],
    );
    block(builder, [0.0, 0.7], [0.5, 0.06], [2.6, 3.2], BRONZE);
    figure(builder, top, 2.1);
}

fn crab(builder: &mut Builder) {
    block(builder, [0.0, 0.0], [3.6, 2.4], [1.0, 2.1], CRAB_METAL);
    for side in [-1.0, 1.0] {
        for index in 0..4 {
            let y = -1.0 + f64::from(index) * 0.65;
            let knee = at(side * 3.6, y * 1.7, 2.4);
            builder.beam([at(side * 1.6, y, 1.4), knee], 0.3, 0.3, CRAB_METAL, PLAIN);
            builder.beam(
                [knee, at(side * 4.3, y * 2.1, 0.0)],
                0.22,
                0.22,
                CRAB_METAL,
                PLAIN,
            );
        }
        builder.beam(
            [at(side * 1.3, 1.0, 1.7), at(side * 2.4, 2.6, 2.6)],
            0.45,
            0.45,
            CRAB_METAL,
            PLAIN,
        );
        block(
            builder,
            [side * 2.5, 3.0],
            [1.1, 1.3],
            [2.3, 3.1],
            CRAB_METAL,
        );
        column(builder, [side * 0.5, 1.1], [2.1, 2.8], 0.14, CRAB_METAL);
    }
}

fn stair_rail(builder: &mut Builder) {
    let tube = |builder: &mut Builder, from: [f64; 3], to: [f64; 3], size: f64| {
        let ends = [at(from[0], from[1], from[2]), at(to[0], to[1], to[2])];
        builder.beam(ends, size, size, RAIL_WHITE, WEATHERED_METAL);
    };
    for side in [-0.06, 1.26] {
        for index in 0..=4 {
            let step = f64::from(index) * 2.25;
            let along = -2.6 + step * 0.55;
            let foot = -step * 0.24;
            let base = [
                at(along, side, foot - 0.1),
                at(along + 0.06, side, foot - 0.1),
            ];
            builder.beam(base, 0.06, 1.05, RAIL_WHITE, WEATHERED_METAL);
        }
        for height in [0.5, 0.93] {
            tube(
                builder,
                [-2.6, side, height],
                [2.35, side, height - 2.16],
                0.06,
            );
        }
    }
}

pub(super) fn draw(builder: &mut Builder, kind: PropKind) {
    match kind {
        PropKind::RioBranco => rio_branco(builder),
        PropKind::Statue => {
            let top = steps(builder, &[(1.5, 0.3, GREY_STONE), (0.95, 1.1, GREY_STONE)]);
            figure(builder, top, 1.85);
        }
        PropKind::Bust => {
            let top = steps(builder, &[(0.9, 0.2, GREY_STONE), (0.55, 1.3, GREY_STONE)]);
            block(builder, [0.0, 0.0], [0.56, 0.3], [top, top + 0.35], BRONZE);
            column(builder, [0.0, 0.0], [top + 0.35, top + 0.72], 0.17, BRONZE);
        }
        PropKind::Monument => {
            let top = steps(builder, &[(2.0, 0.3, GREY_STONE), (1.2, 1.2, WHITE_STONE)]);
            block(builder, [0.0, 0.0], [0.7, 0.45], [top, top + 1.1], BRONZE);
        }
        PropKind::Obelisk => {
            steps(
                builder,
                &[
                    (3.0, 0.4, GREY_STONE),
                    (2.0, 1.2, WHITE_STONE),
                    (1.1, 6.0, WHITE_STONE),
                    (0.85, 4.0, WHITE_STONE),
                ],
            );
            column(builder, [0.0, 0.0], [11.6, 12.4], 0.35, GREY_STONE);
        }
        PropKind::Fountain => {
            let rim = ring(DVec2::ZERO, 2.4, 16);
            for (index, start) in rim.iter().enumerate() {
                let end = rim[(index + 1) % rim.len()];
                builder.beam(
                    [at(start.x, start.y, 0.0), at(end.x, end.y, 0.0)],
                    0.35,
                    0.55,
                    GREY_STONE,
                    PLAIN,
                );
            }
            builder.prism(&rim, at(0.0, 0.0, 0.0), [0.0, 0.3], WATER, PLAIN);
            column(builder, [0.0, 0.0], [0.3, 1.6], 0.25, WHITE_STONE);
            column(builder, [0.0, 0.0], [1.6, 1.8], 0.8, WHITE_STONE);
        }
        PropKind::Crab => crab(builder),
        PropKind::Flagpole => {
            column(builder, [0.0, 0.0], [0.0, 12.0], 0.09, POLE);
            block(builder, [1.05, 0.0], [2.0, 0.04], [10.4, 11.8], FLAG_GREEN);
        }
        PropKind::WaterStairs => {
            for index in 0..10 {
                let along = -2.6 + f64::from(index) * 0.55;
                let top = -f64::from(index) * 0.24;
                block(builder, [along, 0.6], [0.56, 1.2], [-3.4, top], GREY_STONE);
            }
            stair_rail(builder);
        }
        _ => {}
    }
}
