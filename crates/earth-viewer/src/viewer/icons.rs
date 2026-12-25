use earth_core::landmarks::LandmarkKind;

use crate::renderer::Panel;

pub(super) const SIDE_PER_TEXT_SIZE: f64 = 1.2;

const GRID: f64 = 16.0;
const OUTLINE: [f32; 4] = [0.0, 0.0, 0.0, 0.85];
const SHAPE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

type Cells = [u8; 4];

pub(super) fn badge(kind: LandmarkKind, (x, y): (f64, f64), side: f64) -> Vec<Panel> {
    let (left, top) = ((x - side / 2.0).round(), (y - side / 2.0).round());
    let unit = side / GRID;
    let panel = |[from_x, from_y, to_x, to_y]: [f64; 4], color| Panel {
        area: [
            left + from_x * unit,
            top + from_y * unit,
            left + to_x * unit,
            top + to_y * unit,
        ],
        color,
    };
    let (color, cells) = drawing(kind);
    let background = [
        panel([-1.0, -1.0, GRID + 1.0, GRID + 1.0], OUTLINE),
        panel([0.0, 0.0, GRID, GRID], color),
    ];
    background
        .into_iter()
        .chain(cells.iter().map(|cell| panel(cell.map(f64::from), SHAPE)))
        .collect()
}

fn drawing(kind: LandmarkKind) -> ([f32; 4], &'static [Cells]) {
    match kind {
        LandmarkKind::Sight => (
            [0.62, 0.40, 0.02, 1.0],
            &[[7, 2, 9, 4], [6, 4, 10, 11], [3, 11, 13, 14]],
        ),
        LandmarkKind::Hospital => ([0.62, 0.02, 0.03, 1.0], &[[6, 2, 10, 14], [2, 6, 14, 10]]),
        LandmarkKind::Shopping => (
            [0.45, 0.03, 0.28, 1.0],
            &[[3, 6, 13, 14], [6, 2, 10, 3], [5, 3, 6, 6], [10, 3, 11, 6]],
        ),
        LandmarkKind::School => (
            [0.20, 0.10, 0.04, 1.0],
            &[[1, 4, 15, 7], [4, 7, 12, 11], [13, 7, 14, 13]],
        ),
        LandmarkKind::Square => (
            [0.03, 0.27, 0.05, 1.0],
            &[[5, 2, 11, 4], [3, 4, 13, 9], [7, 9, 9, 14]],
        ),
        LandmarkKind::Church => ([0.17, 0.06, 0.40, 1.0], &[[7, 2, 9, 14], [4, 5, 12, 7]]),
        LandmarkKind::Restaurant => (
            [0.70, 0.17, 0.01, 1.0],
            &[
                [3, 2, 4, 6],
                [6, 2, 7, 6],
                [3, 6, 7, 8],
                [4, 8, 6, 14],
                [10, 2, 13, 9],
                [10, 9, 12, 14],
            ],
        ),
        LandmarkKind::Shop => (
            [0.02, 0.15, 0.48, 1.0],
            &[
                [2, 3, 14, 6],
                [3, 7, 5, 14],
                [11, 7, 13, 14],
                [5, 12, 11, 14],
            ],
        ),
        LandmarkKind::Hotel => (
            [0.01, 0.24, 0.27, 1.0],
            &[
                [2, 3, 4, 14],
                [4, 9, 14, 11],
                [5, 6, 8, 9],
                [9, 7, 14, 9],
                [12, 11, 14, 14],
            ],
        ),
    }
}
