use glam::DVec2;

use super::super::builder::{Builder, Color, GRAIN, GRIME, PLAIN, WEATHERED_METAL, WORN};
use super::super::stroke_font;
use super::lathe::turned;
use super::{PropKind, at, block, column};

const SOIL: Color = [0.075, 0.045, 0.025];
const RIM: Color = [0.19, 0.12, 0.10];
const WEED: Color = [0.055, 0.13, 0.022];
const SEAT_STONE: Color = [0.125, 0.074, 0.060];
const SEAT_FOOT: Color = [0.17, 0.125, 0.105];
const DRUM: Color = [0.13, 0.37, 0.018];
const DRUM_LID: Color = [0.075, 0.23, 0.012];
const GRATE_FRAME: Color = [0.045, 0.022, 0.012];
const GRATE_BAR: Color = [0.12, 0.055, 0.03];
const STUB: Color = [0.14, 0.058, 0.042];
const BIG_BIN: Color = [0.22, 0.48, 0.012];
const BIG_BIN_MOUTH: Color = [0.012, 0.016, 0.008];
const POLE: Color = [0.29, 0.28, 0.25];
const POLE_BOX: Color = [0.42, 0.43, 0.41];
const POST: Color = [0.10, 0.11, 0.11];
const PLAQUE: Color = [0.12, 0.048, 0.022];
const MAP_PAPER: Color = [0.55, 0.45, 0.24];
const PLAQUE_INK: Color = [0.72, 0.70, 0.62];
const MAP_STREET: Color = [0.16, 0.085, 0.04];
const BIN: Color = [0.020, 0.16, 0.050];
const BOLLARD: Color = [0.38, 0.37, 0.33];

fn palm_pit(builder: &mut Builder) {
    turned(
        builder,
        DVec2::ZERO,
        &[[0.74, 0.0], [0.72, 0.035], [0.62, 0.035], [0.6, 0.012]],
        24,
        RIM,
        WORN,
    );
    turned(
        builder,
        DVec2::ZERO,
        &[[0.6, 0.012], [0.3, 0.035], [0.0, 0.05]],
        24,
        SOIL,
        GRAIN,
    );
    for blade in 0..46 {
        let angle = f64::from(blade) * 2.4;
        let reach = 0.24 + 0.32 * f64::from(blade % 7) / 7.0;
        let root = DVec2::from_angle(angle) * reach;
        let lean = DVec2::from_angle(angle * 1.7) * 0.07;
        let height = 0.07 + 0.09 * f64::from(blade % 5) / 5.0;
        let ends = [
            at(root.x, root.y, 0.02),
            at(root.x + lean.x, root.y + lean.y, height),
        ];
        builder.beam(ends, 0.022, 0.006, WEED, PLAIN);
    }
}

fn grime(builder: &mut Builder, [x, y]: [f64; 2]) {
    let corners = [[-x, -y], [x, -y], [x, y], [-x, y]].map(|[east, north]| at(east, north, 0.012));
    builder.quad(corners, SOIL, GRIME);
}

fn granite_bench(builder: &mut Builder) {
    grime(builder, [2.5, 0.55]);
    for x in [-1.95, -0.65, 0.65, 1.95] {
        block(builder, [x, 0.0], [0.24, 0.40], [0.0, 0.36], SEAT_FOOT);
    }
    block(builder, [0.0, 0.0], [4.5, 0.50], [0.36, 0.47], SEAT_STONE);
}

fn drum(builder: &mut Builder) {
    grime(builder, [0.55, 0.55]);
    let body = [
        [0.29, 0.0],
        [0.29, 0.28],
        [0.31, 0.3],
        [0.29, 0.32],
        [0.29, 0.58],
        [0.31, 0.6],
        [0.29, 0.62],
        [0.29, 0.9],
    ];
    turned(builder, DVec2::ZERO, &body, 16, DRUM, WORN);
    let lid = [[0.31, 0.9], [0.31, 0.95], [0.0, 0.98]];
    turned(builder, DVec2::ZERO, &lid, 16, DRUM_LID, WORN);
}

fn plaque_face(builder: &mut Builder, side: f64, corners: &[[f64; 2]], color: Color, lift: f64) {
    let depth = side * (0.045 + lift);
    let point = |index: usize| at(-corners[index][0] * side, depth, corners[index][1]);
    for index in 1..corners.len() - 1 {
        builder.triangle([point(0), point(index), point(index + 1)], color, PLAIN);
    }
}

fn map_plaque(builder: &mut Builder) {
    for x in [-1.12, 1.12] {
        column(builder, [x, 0.0], [0.0, 2.1], 0.045, POST);
    }
    block(builder, [0.0, 0.0], [2.2, 0.08], [0.9, 2.05], PLAQUE);
    let island = [
        [-0.85, 1.55],
        [-0.55, 1.72],
        [0.05, 1.70],
        [0.55, 1.52],
        [0.92, 1.16],
        [0.72, 1.08],
        [0.28, 1.34],
        [-0.45, 1.36],
    ];
    for side in [-1.0, 1.0] {
        plaque_face(builder, side, &island, MAP_PAPER, 0.002);
        for street in 0..7 {
            let x = -0.62 + 0.17 * f64::from(street);
            let line = [
                [x, 1.40],
                [x + 0.014, 1.40],
                [x + 0.07, 1.64],
                [x + 0.056, 1.64],
            ];
            plaque_face(builder, side, &line, MAP_STREET, 0.004);
        }
        let avenue = [[-0.7, 1.515], [0.55, 1.445], [0.55, 1.462], [-0.7, 1.532]];
        plaque_face(builder, side, &avenue, MAP_STREET, 0.005);
        let start = glam::DVec2::new(-0.98, 1.86);
        for [from, to] in stroke_font::segments("RECIFE  BAIRRO DO RECIFE", start, 0.092) {
            let across = (to - from).normalize_or_zero().perp() * 0.007;
            let corners = [from + across, from - across, to - across, to + across];
            plaque_face(
                builder,
                side,
                &corners.map(|corner| corner.to_array()),
                PLAQUE_INK,
                0.004,
            );
        }
        for row in 0..4 {
            let top = 1.04;
            let x = -0.98 + 0.52 * f64::from(row);
            for line in 0..3 {
                let y = top + 0.045 * f64::from(line) - 0.06;
                let text = [[x, y], [x + 0.4, y], [x + 0.4, y + 0.016], [x, y + 0.016]];
                plaque_face(builder, side, &text, PLAQUE_INK, 0.002);
            }
        }
    }
}

fn quay_stub(builder: &mut Builder) {
    grime(builder, [0.26, 0.26]);
    block(builder, [0.0, 0.0], [0.2, 0.2], [0.0, 0.42], STUB);
    block(builder, [0.0, 0.0], [0.16, 0.16], [0.42, 0.46], STUB);
}

fn big_bin(builder: &mut Builder) {
    grime(builder, [0.75, 0.75]);
    let body = [
        [0.34, 0.0],
        [0.40, 0.08],
        [0.47, 0.98],
        [0.49, 1.02],
        [0.40, 1.08],
    ];
    turned(builder, DVec2::ZERO, &body, 18, BIG_BIN, WORN);
    turned(
        builder,
        DVec2::ZERO,
        &[[0.40, 1.08], [0.0, 1.05]],
        18,
        BIG_BIN_MOUTH,
        PLAIN,
    );
}

fn drain_grate(builder: &mut Builder) {
    block(
        builder,
        [0.0, 0.0],
        [1.96, 0.42],
        [0.004, 0.014],
        GRATE_FRAME,
    );
    for bar in 0..16 {
        let x = -0.9 + 0.12 * f64::from(bar);
        let corners = [[x, -0.17], [x + 0.055, -0.17], [x + 0.055, 0.17], [x, 0.17]]
            .map(|[east, north]| at(east, north, 0.017));
        builder.quad(corners, GRATE_BAR, WEATHERED_METAL);
    }
}

fn utility_pole(builder: &mut Builder) {
    grime(builder, [0.55, 0.55]);
    let body = [[0.15, 0.0], [0.095, 11.0], [0.0, 11.02]];
    turned(builder, DVec2::ZERO, &body, 12, POLE, WORN);
    block(builder, [0.0, 0.22], [0.46, 0.22], [3.6, 4.25], POLE_BOX);
    for height in [9.6, 10.2, 10.8] {
        block(
            builder,
            [0.0, 0.0],
            [1.0, 0.07],
            [height, height + 0.07],
            POLE,
        );
    }
    builder.beam(
        [at(0.0, 0.0, 7.4), at(0.0, 0.7, 7.7)],
        0.06,
        0.06,
        POLE_BOX,
        PLAIN,
    );
    block(builder, [0.0, 0.78], [0.16, 0.22], [7.6, 7.82], POST);
}

fn pole_bins(builder: &mut Builder) {
    column(builder, [0.0, 0.0], [0.0, 1.25], 0.035, POST);
    for x in [-0.24, 0.24] {
        let body = [[0.14, 0.55], [0.19, 1.08], [0.2, 1.12], [0.0, 1.13]];
        turned(builder, DVec2::new(x, 0.0), &body, 12, BIN, WORN);
    }
}

fn concrete_bollard(builder: &mut Builder) {
    let body = [[0.24, 0.0], [0.22, 0.45], [0.16, 0.6], [0.0, 0.66]];
    turned(builder, DVec2::ZERO, &body, 14, BOLLARD, WORN);
}

pub(super) fn draw(builder: &mut Builder, kind: PropKind) {
    match kind {
        PropKind::PalmPit => palm_pit(builder),
        PropKind::GraniteBench => granite_bench(builder),
        PropKind::Drum => drum(builder),
        PropKind::MapPlaque => map_plaque(builder),
        PropKind::PoleBins => pole_bins(builder),
        PropKind::ConcreteBollard => concrete_bollard(builder),
        PropKind::QuayStub => quay_stub(builder),
        PropKind::BigBin => big_bin(builder),
        PropKind::UtilityPole => utility_pole(builder),
        PropKind::DrainGrate => drain_grate(builder),
        _ => {}
    }
}
