use std::collections::HashMap;

use super::{GRID_CELLS, Palm, Paving, Species, UNKNOWN_HEIGHT, UNKNOWN_TREE_HEIGHT_M};
use crate::geodesy::SEMI_MAJOR_AXIS_M;
use crate::tile::TileId;

pub const WIDEST_CROWN_RADIUS_M: f64 = 32.0;
pub(super) const TREE: u8 = 1;
pub(super) const MANGROVE: u8 = 2;
pub(super) const JITTER_CELLS: f64 = 0.45;
const CROWN_AT_ONE_METRE_M: f64 = 0.712;
const CROWN_EXPONENT: f64 = 0.73;
const OPEN_GROWN_WIDENING: f64 = 0.5;
const FOREST_OPENNESS: f64 = 0.35;
const CROWN_SPREAD: f64 = 0.2;
const COVER_OVERLAP: f64 = 1.2;
const PALM_HEIGHT_M: f64 = 6.0;
const PALM_CROWN_PER_HEIGHT: f64 = 0.8;
const PALM_CROWNS_M: (f64, f64) = (2.5, 7.0);
const PALM_CLEARANCE_CELLS: f64 = 0.7;
const STEPS_ASIDE_CELLS: [f64; 3] = [0.4, 0.8, 1.2];
const DIRECTIONS_ASIDE: u32 = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct VegetationGrid {
    pub(super) kinds: Vec<u8>,
    pub(super) heights: Vec<u8>,
    pub(super) palms: Vec<Palm>,
    pub(super) paving: Option<Paving>,
}

#[derive(Clone, Copy, Debug)]
pub struct VegetationDetail {
    pub block_cells: usize,
    pub widening: f64,
    pub narrowest_crown_m: f64,
    pub widest_crown_m: f64,
}

#[derive(Clone, Copy)]
struct Crown {
    species: Species,
    diameter_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub column: f64,
    pub row: f64,
    pub source_height_m: Option<f64>,
    pub crown_radius_m: f64,
    pub species: Species,
    pub variation: f64,
}

impl VegetationGrid {
    pub fn plant(&self, tile: TileId, detail: VegetationDetail) -> Vec<Tree> {
        let bounds = tile.bounds();
        let cell_height_m = bounds.size.to_radians() * SEMI_MAJOR_AXIS_M / GRID_CELLS as f64;
        let cell_area_m2 = cell_height_m * cell_height_m * bounds.latitude(0.5).to_radians().cos();
        let palms = self.palm_trees(tile);
        let mut palm_cells: HashMap<(i32, i32), Vec<(f64, f64)>> = HashMap::new();
        for palm in &palms {
            let cell = (palm.column as i32, palm.row as i32);
            palm_cells
                .entry(cell)
                .or_default()
                .push((palm.column, palm.row));
        }
        let is_beside_palm = |column: f64, row: f64| {
            (-1..=1).any(|south| {
                (-1..=1).any(|east| {
                    palm_cells
                        .get(&(column as i32 + east, row as i32 + south))
                        .is_some_and(|near| {
                            near.iter()
                                .any(|(x, y)| (x - column).hypot(y - row) < PALM_CLEARANCE_CELLS)
                        })
                })
            })
        };
        let block = detail.block_cells;
        let mut trees = Vec::new();
        let mut cells = Vec::new();
        for first in (0..GRID_CELLS).step_by(block).flat_map(|row| {
            (0..GRID_CELLS)
                .step_by(block)
                .map(move |column| (column, row))
        }) {
            cells.clear();
            let mut expected = 0.0;
            for row in first.1..(first.1 + block).min(GRID_CELLS) {
                for column in first.0..(first.0 + block).min(GRID_CELLS) {
                    let cell = row * GRID_CELLS + column;
                    if self.has_tree(cell) {
                        let crown = self.crown(tile, cell, detail);
                        expected += cell_area_m2 * COVER_OVERLAP
                            / (std::f64::consts::PI * (crown.diameter_m / 2.0).powi(2));
                        cells.push((cell, crown));
                    }
                }
            }
            let Some(&(seed, _)) = cells.first() else {
                continue;
            };
            let mut count = (expected + chance(tile, seed, 0)) as usize;
            if block == 1 && self.tree_neighbors(seed, 1) == 1 {
                count = 1;
            }
            for index in 0..count {
                let salt = 8 + 8 * index as u64;
                let place = (index as f64 + chance(tile, seed, salt)) / count as f64;
                let (cell, crown) =
                    cells[((place * cells.len() as f64) as usize).min(cells.len() - 1)];
                let jitter = |salt| (chance(tile, cell, salt) * 2.0 - 1.0) * JITTER_CELLS;
                let column = (cell % GRID_CELLS) as f64 + 0.5 + jitter(salt + 1);
                let row = (cell / GRID_CELLS) as f64 + 0.5 + jitter(salt + 2);
                let Some((column, row)) = self.off_paving(column, row) else {
                    continue;
                };
                if is_beside_palm(column, row) {
                    continue;
                }
                let spread: f64 = (3..6)
                    .map(|step| chance(tile, cell, salt + step) - 0.5)
                    .sum();
                let diameter_m = (crown.diameter_m * (spread * 2.0 * CROWN_SPREAD).exp())
                    .clamp(detail.narrowest_crown_m, detail.widest_crown_m);
                let height = self.heights[cell];
                trees.push(Tree {
                    column,
                    row,
                    source_height_m: (height != UNKNOWN_HEIGHT).then_some(f64::from(height)),
                    crown_radius_m: diameter_m / 2.0,
                    species: crown.species,
                    variation: chance(tile, cell, salt + 6),
                });
            }
        }
        trees.extend(palms);
        trees
    }

    pub fn kind_at(&self, column_fraction: f64, row_fraction: f64) -> u8 {
        let index =
            |fraction: f64| ((fraction * GRID_CELLS as f64).max(0.0) as usize).min(GRID_CELLS - 1);
        self.kinds[index(row_fraction) * GRID_CELLS + index(column_fraction)]
    }

    fn off_paving(&self, column: f64, row: f64) -> Option<(f64, f64)> {
        let Some(paving) = &self.paving else {
            return Some((column, row));
        };
        let aside = STEPS_ASIDE_CELLS.iter().flat_map(|step| {
            (0..DIRECTIONS_ASIDE).map(move |turn| {
                let angle = f64::from(turn) / f64::from(DIRECTIONS_ASIDE) * std::f64::consts::TAU;
                (column + angle.cos() * step, row + angle.sin() * step)
            })
        });
        if !paving.covers(column / GRID_CELLS as f64, row / GRID_CELLS as f64) {
            return Some((column, row));
        }
        aside.into_iter().find(|(column, row)| {
            paving.is_free_to_move_to(column / GRID_CELLS as f64, row / GRID_CELLS as f64)
        })
    }

    fn crown(&self, tile: TileId, cell: usize, detail: VegetationDetail) -> Crown {
        let openness = 1.0 - f64::from(self.tree_neighbors(cell, 2)) / 25.0;
        let pick = chance(tile, cell, 1);
        let species = if self.kinds[cell] == MANGROVE {
            Species::Mangrove
        } else if openness < FOREST_OPENNESS {
            [Species::Mango, Species::Oiti, Species::Ficus][(pick * 2.999) as usize]
        } else if pick < 0.3 {
            Species::Mango
        } else if pick < 0.6 {
            Species::Oiti
        } else if pick < 0.75 {
            Species::Ficus
        } else {
            Species::Flamboyant
        };
        let height_m = match self.heights[cell] {
            UNKNOWN_HEIGHT => UNKNOWN_TREE_HEIGHT_M,
            height => f64::from(height),
        };
        let diameter_m = CROWN_AT_ONE_METRE_M
            * height_m.powf(CROWN_EXPONENT)
            * (1.0 + OPEN_GROWN_WIDENING * openness)
            * species.crown_form()
            * detail.widening;
        Crown {
            species,
            diameter_m: diameter_m.clamp(detail.narrowest_crown_m, detail.widest_crown_m),
        }
    }

    fn tree_neighbors(&self, cell: usize, reach: usize) -> u32 {
        let (column, row) = (cell % GRID_CELLS, cell / GRID_CELLS);
        let around =
            |place: usize| place.saturating_sub(reach)..=(place + reach).min(GRID_CELLS - 1);
        around(row)
            .flat_map(|y| around(column).map(move |x| y * GRID_CELLS + x))
            .filter(|near| self.has_tree(*near))
            .count() as u32
    }

    fn palm_trees(&self, tile: TileId) -> Vec<Tree> {
        let bounds = tile.bounds();
        self.palms
            .iter()
            .map(|palm| {
                let (column, row) = bounds.fractions(palm.latitude, palm.longitude);
                let (column, row) = (column * GRID_CELLS as f64, row * GRID_CELLS as f64);
                let cell = row as usize * GRID_CELLS + column as usize;
                let mapped = self.has_tree(cell) && self.heights[cell] != UNKNOWN_HEIGHT;
                let height_m = palm
                    .height_m
                    .or(mapped.then(|| f64::from(self.heights[cell])));
                let crown_m = palm
                    .crown_m
                    .unwrap_or_else(|| height_m.unwrap_or(PALM_HEIGHT_M) * PALM_CROWN_PER_HEIGHT);
                Tree {
                    column,
                    row,
                    source_height_m: Some(height_m.unwrap_or(PALM_HEIGHT_M)),
                    crown_radius_m: crown_m.clamp(PALM_CROWNS_M.0, PALM_CROWNS_M.1) / 2.0,
                    species: Species::Palm,
                    variation: chance(tile, cell, 2),
                }
            })
            .collect()
    }

    fn has_tree(&self, cell: usize) -> bool {
        matches!(self.kinds[cell], TREE | MANGROVE)
    }
}

pub(super) fn chance(tile: TileId, cell: usize, salt: u64) -> f64 {
    let place = u64::from(tile.x) << 40 ^ u64::from(tile.y) << 20 ^ (cell as u64) << 2 ^ salt;
    let mut mixed = place.wrapping_add(0x9E37_79B9_7F4A_7C15);
    mixed = (mixed ^ mixed >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    (mixed ^ mixed >> 31) as f64 / u64::MAX as f64
}
