use std::f64::consts::TAU;

use glam::DVec2;

use super::super::builder::{Builder, GRAIN, WORN};
use super::ceramics::{BEIGE, BRONZE, BRONZE_DARK, BROWN, CLAY, CONCRETE, bust, duck};
use super::lathe::{ball, tube, turned};
use super::{PropKind, block};

fn totem(builder: &mut Builder, variant: u8) {
    block(builder, [0.0, 0.0], [0.62, 0.62], [-0.04, 0.45], CONCRETE);
    let profiles: [&[[f64; 2]]; 6] = [
        &[
            [0.22, 0.45],
            [0.16, 0.9],
            [0.25, 1.15],
            [0.14, 1.45],
            [0.24, 1.75],
            [0.1, 1.95],
            [0.19, 2.15],
            [0.0, 2.35],
        ],
        &[
            [0.18, 0.45],
            [0.24, 0.7],
            [0.24, 1.5],
            [0.3, 1.6],
            [0.14, 1.7],
            [0.14, 1.9],
            [0.22, 2.0],
            [0.0, 2.05],
        ],
        &[
            [0.26, 0.45],
            [0.2, 0.55],
            [0.17, 1.6],
            [0.28, 1.75],
            [0.2, 1.95],
            [0.26, 2.15],
            [0.12, 2.4],
            [0.0, 2.45],
        ],
        &[
            [0.2, 0.45],
            [0.27, 0.8],
            [0.15, 1.1],
            [0.27, 1.4],
            [0.15, 1.7],
            [0.2, 1.8],
            [0.0, 1.85],
        ],
        &[
            [0.19, 0.45],
            [0.19, 1.2],
            [0.27, 1.3],
            [0.16, 1.42],
            [0.16, 2.1],
            [0.24, 2.22],
            [0.0, 2.3],
        ],
        &[
            [0.24, 0.45],
            [0.13, 1.0],
            [0.2, 1.55],
            [0.26, 1.8],
            [0.08, 2.0],
            [0.0, 2.02],
        ],
    ];
    let color = if variant.is_multiple_of(2) {
        BROWN
    } else {
        CLAY
    };
    turned(
        builder,
        DVec2::ZERO,
        profiles[usize::from(variant)],
        12,
        color,
        GRAIN,
    );
    let head = [2.45, 2.2, 2.55, 2.0, 2.42, 2.18][usize::from(variant)];
    match variant {
        0 => ball(builder, [0.0, 0.0, head], 0.14, 10, CLAY, GRAIN),
        1 => duck(builder, head - 0.3, BROWN),
        2 => bust(builder, head - 0.25, CLAY),
        3 => {
            for side in [-0.1, 0.1] {
                tube(
                    builder,
                    [[side, 0.0, head - 0.2], [side * 2.4, 0.0, head + 0.25]],
                    [0.06, 0.02],
                    6,
                    BROWN,
                    WORN,
                );
            }
            ball(builder, [0.0, 0.0, head], 0.15, 10, BROWN, GRAIN);
        }
        4 => bust(builder, head - 0.25, BROWN),
        _ => ball(builder, [0.0, 0.0, head], 0.2, 10, BROWN, GRAIN),
    }
}

fn twin_figure(builder: &mut Builder) {
    block(builder, [0.0, 0.0], [0.8, 0.8], [-0.04, 0.6], BEIGE);
    let body = [
        [0.28, 0.6],
        [0.22, 1.2],
        [0.27, 1.65],
        [0.1, 1.9],
        [0.0, 1.92],
    ];
    turned(builder, DVec2::ZERO, &body, 12, CLAY, GRAIN);
    ball(builder, [0.0, 0.02, 2.1], 0.19, 10, CLAY, GRAIN);
    turned(
        builder,
        DVec2::ZERO,
        &[[0.22, 2.2], [0.05, 2.45], [0.0, 2.47]],
        10,
        BROWN,
        WORN,
    );
}

fn serpent(builder: &mut Builder) {
    let spine = |step: i32| {
        let along = -5.5 + f64::from(step) * 0.34;
        [
            (along * 1.4).sin() * 0.55,
            along,
            0.2 + (along * 0.9).sin().max(0.0) * 0.55,
        ]
    };
    for step in 0..32 {
        let width = 0.1 + 0.14 * (f64::from(step) / 32.0 * TAU / 2.0).sin();
        tube(
            builder,
            [spine(step), spine(step + 1)],
            [width, width],
            8,
            BRONZE,
            WORN,
        );
    }
    let [x, y, z] = spine(32);
    tube(
        builder,
        [[x, y, z], [x, y + 0.25, z + 0.6]],
        [0.14, 0.12],
        8,
        BRONZE,
        WORN,
    );
    ball(
        builder,
        [x, y + 0.34, z + 0.68],
        0.19,
        10,
        BRONZE_DARK,
        GRAIN,
    );
}

fn green_beast(builder: &mut Builder) {
    let body = |y: f64, z: f64| [0.0, y, z];
    tube(
        builder,
        [body(-0.5, 0.35), body(0.2, 0.55)],
        [0.24, 0.33],
        12,
        BRONZE,
        WORN,
    );
    tube(
        builder,
        [body(0.2, 0.55), body(0.45, 1.05)],
        [0.22, 0.14],
        10,
        BRONZE,
        WORN,
    );
    ball(builder, body(0.55, 1.18), 0.2, 10, BRONZE_DARK, GRAIN);
    for (x, y) in [(-0.2, -0.45), (0.2, -0.45), (-0.2, 0.25), (0.2, 0.25)] {
        tube(
            builder,
            [[x, y, -0.05], [x * 0.8, y, 0.42]],
            [0.07, 0.1],
            8,
            BRONZE_DARK,
            WORN,
        );
    }
    tube(
        builder,
        [body(-0.5, 0.35), body(-0.95, 0.75)],
        [0.1, 0.02],
        8,
        BRONZE,
        WORN,
    );
}

pub(super) fn draw(builder: &mut Builder, kind: PropKind) {
    match kind {
        PropKind::TotemBeads => totem(builder, 0),
        PropKind::TotemBird => totem(builder, 1),
        PropKind::TotemBust => totem(builder, 2),
        PropKind::TotemHorns => totem(builder, 3),
        PropKind::TotemWoman => totem(builder, 4),
        PropKind::TotemEgg => totem(builder, 5),
        PropKind::TwinFigure => twin_figure(builder),
        PropKind::Serpent => serpent(builder),
        PropKind::GreenBeast => green_beast(builder),
        _ => {}
    }
}
