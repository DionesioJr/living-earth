use glam::DVec2;

use super::super::builder::{Builder, Color, GRAIN, PLAIN, WORN};
use super::lathe::turned;
use super::{PropKind, at, block, column};

const SOIL: Color = [0.075, 0.045, 0.025];
const RIM: Color = [0.19, 0.12, 0.10];
const WEED: Color = [0.055, 0.13, 0.022];
const GRANITE: Color = [0.29, 0.28, 0.27];
const GRANITE_FOOT: Color = [0.20, 0.19, 0.18];
const DRUM: Color = [0.012, 0.11, 0.062];
const DRUM_LID: Color = [0.008, 0.062, 0.036];
const POST: Color = [0.10, 0.11, 0.11];
const PLAQUE: Color = [0.14, 0.060, 0.028];
const MAP_PAPER: Color = [0.55, 0.50, 0.38];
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

fn granite_bench(builder: &mut Builder) {
    for x in [-1.15, 1.15] {
        block(builder, [x, 0.0], [0.34, 0.42], [0.0, 0.36], GRANITE_FOOT);
    }
    block(builder, [0.0, 0.0], [3.0, 0.52], [0.36, 0.5], GRANITE);
}

fn drum(builder: &mut Builder) {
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

fn map_plaque(builder: &mut Builder) {
    for x in [-0.55, 0.55] {
        column(builder, [x, 0.0], [0.0, 1.0], 0.04, POST);
    }
    block(builder, [0.0, 0.0], [1.3, 0.08], [0.95, 1.85], PLAQUE);
    for side in [-0.045, 0.045] {
        block(builder, [0.0, side], [1.0, 0.012], [1.05, 1.62], MAP_PAPER);
    }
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
        _ => {}
    }
}
