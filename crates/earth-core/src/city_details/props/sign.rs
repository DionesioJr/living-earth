use std::f64::consts::TAU;

use glam::DVec2;

use super::super::builder::{Builder, Color, PLAIN, WORN};
use super::{at, block};

const LENGTH_M: f64 = 11.4;
const HEIGHT_M: f64 = 2.5;
const DEPTH_M: f64 = 0.55;
const BLUE: Color = [0.012, 0.28, 0.50];
const WHITE: Color = [0.72, 0.72, 0.70];
const BASE: Color = [0.018, 0.075, 0.19];
const LOGO_M: f64 = 2.3;
const WEDGES: [Color; 8] = [
    [0.62, 0.05, 0.035],
    [0.75, 0.24, 0.015],
    [0.78, 0.52, 0.015],
    [0.22, 0.45, 0.04],
    [0.015, 0.32, 0.30],
    [0.02, 0.20, 0.52],
    [0.04, 0.38, 0.55],
    [0.72, 0.36, 0.05],
];

fn logo(builder: &mut Builder, centre_x: f64) {
    let radius = LOGO_M * 0.52;
    let centre_z = radius * 0.93 + 0.06;
    let corner = |index: usize| {
        let angle = TAU * (index as f64 + 0.5) / 8.0;
        DVec2::from_angle(angle) * radius
    };
    for index in 0..16 {
        let color = WEDGES[(index * 5 / 2) % 8];
        let rim = |step: usize| {
            let from = corner(step / 2);
            let to = corner(step.div_ceil(2));
            from.midpoint(to)
        };
        for side in [-DEPTH_M / 2.0, DEPTH_M / 2.0] {
            let point = |offset: DVec2| at(centre_x + offset.x, side, centre_z + offset.y);
            builder.triangle(
                [point(DVec2::ZERO), point(rim(index)), point(rim(index + 1))],
                color,
                WORN,
            );
        }
        let edge = [rim(index), rim(index + 1)];
        let [near, far] = [-DEPTH_M / 2.0, DEPTH_M / 2.0]
            .map(|side| edge.map(|offset| at(centre_x + offset.x, side, centre_z + offset.y)));
        builder.quad([near[0], near[1], far[1], far[0]], color, PLAIN);
    }
}

pub(super) fn draw(builder: &mut Builder) {
    block(
        builder,
        [0.0, 0.0],
        [LENGTH_M + 0.9, DEPTH_M + 0.9],
        [0.0, 0.06],
        BASE,
    );
    logo(builder, LENGTH_M / 2.0 - LOGO_M / 2.0);
    let slot = (LENGTH_M - LOGO_M) / 6.0;
    for (index, letter) in (0_u32..).zip(['R', 'E', 'C', 'I', 'F', 'E']) {
        let width = slot * if letter == 'I' { 0.27 } else { 0.86 };
        let width = if letter == 'I' { width * 1.35 } else { width };
        let left = LENGTH_M / 2.0 - LOGO_M - f64::from(index) * slot - (slot - width) / 2.0;
        let color = if index < 3 { BLUE } else { WHITE };
        extruded(builder, &outline(letter), left, width, color);
    }
}

fn outline(letter: char) -> Vec<Vec<DVec2>> {
    let ring = |points: &[[f64; 2]]| points.iter().map(|at| DVec2::from_array(*at)).collect();
    match letter {
        'R' => vec![
            ring(&[
                [0.0, 0.0],
                [0.28, 0.0],
                [0.28, 0.36],
                [0.44, 0.36],
                [0.66, 0.0],
                [1.0, 0.0],
                [0.72, 0.41],
                [0.88, 0.48],
                [0.97, 0.59],
                [0.99, 0.70],
                [0.96, 0.84],
                [0.86, 0.94],
                [0.72, 0.99],
                [0.55, 1.0],
                [0.0, 1.0],
            ]),
            ring(&[
                [0.28, 0.57],
                [0.55, 0.57],
                [0.68, 0.61],
                [0.72, 0.69],
                [0.68, 0.76],
                [0.55, 0.79],
                [0.28, 0.79],
            ]),
        ],
        'E' => vec![ring(&[
            [0.0, 0.0],
            [0.90, 0.0],
            [0.90, 0.21],
            [0.30, 0.21],
            [0.30, 0.40],
            [0.80, 0.40],
            [0.80, 0.60],
            [0.30, 0.60],
            [0.30, 0.79],
            [0.90, 0.79],
            [0.90, 1.0],
            [0.0, 1.0],
        ])],
        'F' => vec![ring(&[
            [0.0, 0.0],
            [0.30, 0.0],
            [0.30, 0.39],
            [0.78, 0.39],
            [0.78, 0.60],
            [0.30, 0.60],
            [0.30, 0.79],
            [0.90, 0.79],
            [0.90, 1.0],
            [0.0, 1.0],
        ])],
        'C' => {
            let arc = |radius: DVec2, step: u32| {
                let angle = (40.0 + 280.0 * f64::from(step) / 24.0).to_radians();
                DVec2::new(0.52, 0.5) + radius * DVec2::from_angle(angle)
            };
            let outer = (0..=24).map(|step| arc(DVec2::new(0.52, 0.51), step));
            let inner = (0..=24).rev().map(|step| arc(DVec2::new(0.22, 0.28), step));
            vec![outer.chain(inner).collect()]
        }
        _ => vec![ring(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])],
    }
}

fn extruded(builder: &mut Builder, rings: &[Vec<DVec2>], left: f64, width: f64, color: Color) {
    let point =
        |mark: DVec2, depth: f64| at(left - mark.x * width, depth, 0.06 + mark.y * HEIGHT_M);
    for depth in [-DEPTH_M / 2.0, DEPTH_M / 2.0] {
        builder.polygon(rings, &|mark| point(mark, depth), color, WORN);
    }
    for ring in rings {
        for (index, start) in ring.iter().enumerate() {
            let end = ring[(index + 1) % ring.len()];
            builder.quad(
                [
                    point(*start, -DEPTH_M / 2.0),
                    point(end, -DEPTH_M / 2.0),
                    point(end, DEPTH_M / 2.0),
                    point(*start, DEPTH_M / 2.0),
                ],
                color,
                WORN,
            );
        }
    }
}
