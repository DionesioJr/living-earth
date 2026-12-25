use super::super::builder::{Builder, Color};
use super::block;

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
const COLORS: [Color; 6] = [
    [0.03, 0.09, 0.22],
    [0.45, 0.22, 0.05],
    [0.62, 0.40, 0.05],
    [0.02, 0.28, 0.40],
    [0.36, 0.08, 0.20],
    [0.55, 0.05, 0.05],
];

pub(super) fn draw(builder: &mut Builder) {
    let slot = LENGTH_M / LETTERS.len() as f64;
    let cell = [slot * 0.8 / 4.0, HEIGHT_M / 5.0];
    for (index, (letter, color)) in (0_u32..).zip(LETTERS.iter().zip(COLORS)) {
        let left = LENGTH_M / 2.0 - f64::from(index) * slot - slot * 0.1;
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
                    [top - cell[1], top],
                    color,
                );
            }
        }
    }
}
