use std::f64::consts::TAU;

use glam::DVec2;

use super::super::builder::{Builder, Color, GRAIN, TILED, WORN};
use super::lathe::{ball, tube, turned};
use super::{PropKind, block};

const TILE_GREEN: Color = [0.14, 0.20, 0.15];
const TILE_DEEP: Color = [0.085, 0.13, 0.095];
pub(super) const BRONZE: Color = [0.030, 0.11, 0.075];
pub(super) const BRONZE_DARK: Color = [0.018, 0.065, 0.046];
const RUST_STONE: Color = [0.20, 0.085, 0.040];
pub(super) const BEIGE: Color = [0.44, 0.34, 0.18];
const ORANGE: Color = [0.46, 0.17, 0.028];
const OCHRE: Color = [0.48, 0.28, 0.055];
pub(super) const BROWN: Color = [0.11, 0.048, 0.022];
pub(super) const CLAY: Color = [0.24, 0.10, 0.040];
const WHITE: Color = [0.56, 0.53, 0.44];
pub(super) const CONCRETE: Color = [0.34, 0.33, 0.30];
const WOOD: Color = [0.12, 0.060, 0.028];
const DRAWING: Color = [0.16, 0.085, 0.030];

pub(super) fn duck(builder: &mut Builder, height: f64, color: Color) {
    let at = |y: f64, z: f64| [0.0, y, height + z];
    tube(
        builder,
        [at(-0.42, 0.20), at(-0.18, 0.18)],
        [0.02, 0.17],
        10,
        color,
        WORN,
    );
    tube(
        builder,
        [at(-0.18, 0.18), at(0.18, 0.20)],
        [0.17, 0.15],
        10,
        color,
        WORN,
    );
    tube(
        builder,
        [at(0.16, 0.22), at(0.34, 0.42)],
        [0.10, 0.055],
        8,
        color,
        WORN,
    );
    tube(
        builder,
        [at(0.34, 0.42), at(0.27, 0.62)],
        [0.055, 0.05],
        8,
        color,
        WORN,
    );
    tube(
        builder,
        [at(0.27, 0.62), at(0.36, 0.69)],
        [0.05, 0.065],
        8,
        color,
        WORN,
    );
    ball(builder, at(0.38, 0.69), 0.07, 8, color, WORN);
    tube(
        builder,
        [at(0.42, 0.69), at(0.60, 0.63)],
        [0.035, 0.012],
        6,
        color,
        WORN,
    );
    for side in [-0.15, 0.15] {
        tube(
            builder,
            [
                [side, 0.08, height + 0.27],
                [side * 0.5, -0.36, height + 0.25],
            ],
            [0.08, 0.02],
            6,
            BRONZE_DARK,
            WORN,
        );
    }
}

fn bird_plinth(builder: &mut Builder) {
    block(builder, [0.0, 0.0], [0.72, 0.72], [-0.05, 0.78], RUST_STONE);
    block(builder, [0.0, 0.0], [0.6, 0.6], [0.78, 0.82], BRONZE_DARK);
    duck(builder, 0.82, BRONZE);
}

fn veiled_figure(builder: &mut Builder) {
    for row in 0..4 {
        let base = f64::from(row) * 0.29;
        let width = if row % 2 == 0 { 0.84 } else { 0.8 };
        block(
            builder,
            [0.0, 0.0],
            [width, width],
            [base - 0.02, base + 0.27],
            BEIGE,
        );
    }
    block(builder, [0.0, 0.0], [0.9, 0.9], [1.14, 1.22], BEIGE);
    let body = [
        [0.36, 1.22],
        [0.31, 1.7],
        [0.25, 2.2],
        [0.29, 2.55],
        [0.22, 2.75],
        [0.17, 2.85],
        [0.19, 3.0],
        [0.15, 3.12],
        [0.0, 3.18],
    ];
    turned(builder, DVec2::ZERO, &body, 14, BRONZE, WORN);
    tube(
        builder,
        [[0.0, -0.1, 3.05], [0.0, -0.2, 2.1]],
        [0.12, 0.2],
        10,
        BRONZE_DARK,
        WORN,
    );
    ball(builder, [0.0, 0.11, 2.95], 0.1, 8, BRONZE_DARK, WORN);
}

fn portal(builder: &mut Builder) {
    let tiles = |builder: &mut Builder, x: f64, width: f64, height: [f64; 2]| {
        let corners = super::super::builder::rectangle(DVec2::new(x, 0.0), DVec2::Y, width, 0.62);
        builder.prism(
            &corners,
            super::at(0.0, 0.0, 0.0),
            height,
            TILE_GREEN,
            TILED,
        );
    };
    for side in [-0.82, 0.82] {
        tiles(builder, side, 0.62, [-0.05, 2.75]);
    }
    tiles(builder, 0.0, 2.26, [3.45, 4.0]);
    for slice in 0..10 {
        let x = -0.51 + 1.02 * (f64::from(slice) + 0.5) / 10.0;
        let rise = (1.0 - (x / 0.51).powi(2)).max(0.0).sqrt() * 0.5;
        tiles(builder, x, 0.104, [2.75 + rise, 3.45]);
    }
    tiles(builder, 0.0, 0.8, [4.0, 4.2]);
    let neck = [
        [0.2, 4.2],
        [0.25, 4.28],
        [0.16, 4.36],
        [0.24, 4.44],
        [0.15, 4.52],
    ];
    turned(builder, DVec2::ZERO, &neck, 14, BRONZE, WORN);
    let egg = [
        [0.15, 4.52],
        [0.29, 4.75],
        [0.27, 4.96],
        [0.16, 5.12],
        [0.0, 5.18],
    ];
    turned(builder, DVec2::ZERO, &egg, 14, BROWN, GRAIN);
}

fn pillar(builder: &mut Builder, steps: &[(f64, f64)]) {
    let mut base = -0.05;
    for (top, width) in steps {
        let corners = super::super::builder::rectangle(DVec2::ZERO, DVec2::Y, *width, *width);
        builder.prism(
            &corners,
            super::at(0.0, 0.0, 0.0),
            [base, *top],
            TILE_GREEN,
            TILED,
        );
        block(
            builder,
            [0.0, 0.0],
            [width + 0.05, width + 0.05],
            [top - 0.05, *top],
            TILE_DEEP,
        );
        base = *top;
    }
}

fn map_panel(builder: &mut Builder) {
    for x in [-1.0, 1.0] {
        block(builder, [x, 0.0], [0.1, 0.12], [-0.05, 1.65], WOOD);
    }
    block(builder, [0.0, 0.0], [1.9, 0.08], [0.55, 1.62], BEIGE);
    for height in [0.53, 1.62] {
        block(
            builder,
            [0.0, 0.0],
            [2.1, 0.12],
            [height, height + 0.08],
            WOOD,
        );
    }
    for face in [-0.05, 0.05] {
        let line = |from: [f64; 2], to: [f64; 2]| [[from[0], face, from[1]], [to[0], face, to[1]]];
        let coast = [
            [-0.8, 0.75],
            [-0.4, 0.95],
            [-0.45, 1.3],
            [0.0, 1.45],
            [0.15, 1.05],
            [0.55, 0.85],
            [0.8, 1.35],
        ];
        for pair in coast.windows(2) {
            tube(
                builder,
                line(pair[0], pair[1]),
                [0.018, 0.018],
                4,
                DRAWING,
                WORN,
            );
        }
        for index in 0..7 {
            let x = -0.75 + 0.25 * f64::from(index);
            tube(
                builder,
                line([x, 0.68], [x + 0.1, 0.68 + 0.1 * f64::from(index % 3)]),
                [0.01, 0.01],
                3,
                DRAWING,
                WORN,
            );
        }
    }
}

fn platform(builder: &mut Builder) {
    block(builder, [0.0, 0.0], [3.0, 14.4], [-1.2, 1.0], CONCRETE);
    block(builder, [0.0, 0.0], [3.3, 14.7], [1.0, 1.18], CONCRETE);
}

fn studded_column(builder: &mut Builder, height: f64) {
    let drum = [[0.62, -0.02], [0.62, 0.28], [0.5, 0.32], [0.0, 0.32]];
    turned(builder, DVec2::ZERO, &drum, 18, CONCRETE, WORN);
    let bands = 5;
    for band in 0..bands {
        let base = 0.32 + height * f64::from(band) / f64::from(bands);
        let rise = height / f64::from(bands);
        let radius = 0.30 - 0.008 * f64::from(band);
        let color = if band % 2 == 0 { ORANGE } else { OCHRE };
        let bulge = [
            [radius, base],
            [radius + 0.05, base + rise * 0.5],
            [radius, base + rise],
        ];
        turned(builder, DVec2::ZERO, &bulge, 16, color, WORN);
        let ring = [
            [radius, base + rise - 0.08],
            [radius + 0.07, base + rise - 0.04],
            [radius, base + rise],
        ];
        turned(builder, DVec2::ZERO, &ring, 16, BROWN, WORN);
        for stud in 0..12 {
            let spot = DVec2::from_angle(TAU * f64::from(stud) / 12.0) * (radius + 0.07);
            ball(
                builder,
                [spot.x, spot.y, base + rise - 0.04],
                0.04,
                6,
                BROWN,
                GRAIN,
            );
        }
    }
}

pub(super) fn bust(builder: &mut Builder, base: f64, color: Color) {
    let body = [
        [0.3, base],
        [0.34, base + 0.14],
        [0.14, base + 0.36],
        [0.09, base + 0.46],
    ];
    turned(builder, DVec2::ZERO, &body, 12, color, WORN);
    ball(builder, [0.0, 0.0, base + 0.62], 0.17, 10, color, WORN);
    ball(builder, [0.0, -0.1, base + 0.66], 0.13, 8, color, GRAIN);
}

fn crowned(builder: &mut Builder, variant: u8) {
    let height = [3.0, 3.25, 3.5, 3.1][usize::from(variant)];
    studded_column(builder, height);
    let top = 0.32 + height;
    let cap = [
        [0.3, top],
        [0.4, top + 0.08],
        [0.22, top + 0.16],
        [0.0, top + 0.17],
    ];
    turned(builder, DVec2::ZERO, &cap, 14, BROWN, WORN);
    match variant {
        0 => duck(builder, top + 0.1, WHITE),
        1 => bust(builder, top + 0.15, ORANGE),
        2 => duck(builder, top + 0.1, CLAY),
        _ => bust(builder, top + 0.15, WHITE),
    }
}

pub(super) fn draw(builder: &mut Builder, kind: PropKind) {
    match kind {
        PropKind::BirdPlinth => bird_plinth(builder),
        PropKind::VeiledFigure => veiled_figure(builder),
        PropKind::Portal => portal(builder),
        PropKind::PillarTall => pillar(builder, &[(4.2, 0.95), (7.0, 0.78), (9.0, 0.6)]),
        PropKind::PillarShort => pillar(builder, &[(3.6, 0.85), (6.6, 0.66)]),
        PropKind::MapPanel => map_panel(builder),
        PropKind::Platform => platform(builder),
        PropKind::CrownedBirdWhite => crowned(builder, 0),
        PropKind::CrownedBustOrange => crowned(builder, 1),
        PropKind::CrownedBirdClay => crowned(builder, 2),
        PropKind::CrownedBustWhite => crowned(builder, 3),
        _ => {}
    }
}
