use crate::geodesy::SEMI_MAJOR_AXIS_M;
use crate::mesh::GridStride;
use crate::terrain::Heightfield;
use crate::tile::{TILE_CELLS, TileId};

use super::visibility::TileShape;

const UNKNOWN_RELIEF_M: f64 = 500.0;
const HIGHEST_TIDE_M: f64 = 2.0;

#[derive(Clone, Copy, Debug)]
pub struct Elevations {
    pub lowest_m: f64,
    pub highest_m: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct DetailStep {
    pub stride: GridStride,
    pub typical_error_m: f64,
    pub peak_error_m: f64,
    pub curve_error_m: f64,
}

pub struct TileDetail {
    pub elevations: Elevations,
    pub steps: Vec<DetailStep>,
    pub(super) shape: TileShape,
    pub(super) children: [TileShape; 4],
}

impl TileDetail {
    pub fn new(tile: TileId, field: &Heightfield) -> Self {
        let (lowest, highest) = field.range();
        let highest = if lowest < 0.0 {
            f64::from(highest).max(HIGHEST_TIDE_M)
        } else {
            f64::from(highest)
        };
        let cell = (tile.bounds().size / TILE_CELLS as f64).to_radians();
        let sagitta = |cells: usize, shrink: f64| {
            (cell * cells as f64 * shrink).powi(2) * SEMI_MAJOR_AXIS_M / 8.0
        };
        let (mut typical_error_m, mut peak_error_m) = (0.0_f64, 0.0_f64);
        let steps = GridStride::choices(tile)
            .into_iter()
            .map(|stride| {
                let (typical, peak) = field.simplification_error(stride.columns, stride.rows);
                typical_error_m = typical_error_m.max(typical);
                peak_error_m = peak_error_m.max(peak);
                DetailStep {
                    stride,
                    typical_error_m,
                    peak_error_m,
                    curve_error_m: sagitta(stride.rows, 1.0)
                        + sagitta(stride.columns, tile.bounds().widest_parallel()),
                }
            })
            .collect();
        Self {
            elevations: Elevations {
                lowest_m: f64::from(lowest),
                highest_m: highest,
            },
            steps,
            shape: TileShape::new(tile),
            children: tile.children().map(TileShape::new),
        }
    }

    pub(super) fn coarsest(&self, is_accurate: impl Fn(&DetailStep) -> bool) -> GridStride {
        self.steps
            .iter()
            .rev()
            .find(|step| is_accurate(step))
            .map_or(GridStride::FULL, |step| step.stride)
    }
}

impl Elevations {
    pub(super) fn widened(self) -> Self {
        Self {
            lowest_m: self.lowest_m - UNKNOWN_RELIEF_M,
            highest_m: self.highest_m + UNKNOWN_RELIEF_M,
        }
    }
}
