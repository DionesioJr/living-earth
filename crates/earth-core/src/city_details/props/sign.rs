use std::f64::consts::TAU;

use glam::DVec2;

use super::super::builder::{Builder, Color, PLAIN, WORN};
use super::{at, block};

const LENGTH_M: f64 = 11.4;
const HEIGHT_M: f64 = 2.5;
const DEPTH_M: f64 = 0.55;
const LETTERS: [[&str; 5]; 6] = [
    ["###.", "#..#", "###.", "#.#.", "#..#"],
    ["####", "#...", "###.", "#...", "####"],
    [".###", "#...", "#...", "#...", ".###"],
    ["###.", ".#..", ".#..", ".#..", "###."],
    ["####", "#...", "###.", "#...", "#..."],
    ["####", "#...", "###.", "#...", "####"],
];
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
    let slot = (LENGTH_M - LOGO_M) / LETTERS.len() as f64;
    let cell = [slot * 0.86 / 4.0, HEIGHT_M / 5.0];
    for (index, letter) in (0_u32..).zip(LETTERS) {
        let left = LENGTH_M / 2.0 - LOGO_M - f64::from(index) * slot - slot * 0.07;
        let color = if index < 3 { BLUE } else { WHITE };
        for (row, line) in (0_u32..).zip(letter) {
            for (column, mark) in (0_u32..).zip(line.bytes()) {
                if mark != b'#' {
                    continue;
                }
                let x = left - (f64::from(column) + 0.5) * cell[0];
                let top = HEIGHT_M - f64::from(row) * cell[1];
                block(
                    builder,
                    [x, 0.0],
                    [cell[0], DEPTH_M],
                    [top - cell[1] + 0.06, top + 0.06],
                    color,
                );
            }
        }
    }
}
