use super::Heightfield;
use crate::tile::{TILE_CELLS, TILE_SAMPLES};
use crate::water::{WaterClass, WaterMask};

const UNSURVEYED_WATER_BED_M: i16 = -2;
const LOWEST_SHORE_M: i16 = 2;
const SHORE_CELLS: usize = 8;
const TIDAL_TOP_M: i16 = 4;
const SMALLEST_LAKE_CELLS: usize = 24;

impl Heightfield {
    pub(super) fn lower_under_water(&mut self, mask: &WaterMask) {
        for (height, class) in self.samples.iter_mut().zip(mask.classes()) {
            let is_water = matches!(
                class,
                WaterClass::Ocean | WaterClass::River | WaterClass::Lake
            );
            if is_water && (-1..=0).contains(height) {
                *height = UNSURVEYED_WATER_BED_M;
            }
        }
    }

    pub(super) fn level_lakes(&mut self, mask: &WaterMask) {
        let mut visited = vec![false; self.samples.len()];
        for start in 0..self.samples.len() {
            if visited[start] || mask.classes()[start] != WaterClass::Lake {
                continue;
            }
            let body = lake_around(mask, start, &mut visited);
            if body.len() < SMALLEST_LAKE_CELLS {
                continue;
            }
            let mut heights: Vec<i16> = body.iter().map(|index| self.samples[*index]).collect();
            let (_, level, _) = heights.select_nth_unstable(body.len() / 2);
            if *level > TIDAL_TOP_M {
                let level = *level;
                for index in body {
                    self.samples[index] = level;
                }
            }
        }
    }

    pub(super) fn raise_shore(&mut self, mask: &WaterMask) {
        for (index, class) in mask.classes().iter().enumerate() {
            let is_low_land = *class == WaterClass::Land && self.samples[index] < LOWEST_SHORE_M;
            if is_low_land && is_near_ocean(mask, index % TILE_SAMPLES, index / TILE_SAMPLES) {
                self.samples[index] = LOWEST_SHORE_M;
            }
        }
    }
}

fn is_near_ocean(mask: &WaterMask, column: usize, row: usize) -> bool {
    let around =
        |center: usize| center.saturating_sub(SHORE_CELLS)..=(center + SHORE_CELLS).min(TILE_CELLS);
    around(row).any(|row| around(column).any(|column| mask.at(column, row) == WaterClass::Ocean))
}

fn lake_around(mask: &WaterMask, start: usize, visited: &mut [bool]) -> Vec<usize> {
    let mut body = vec![start];
    visited[start] = true;
    let mut next = 0;
    while next < body.len() {
        let (column, row) = (body[next] % TILE_SAMPLES, body[next] / TILE_SAMPLES);
        next += 1;
        let neighbours = [
            (column > 0).then(|| (column - 1, row)),
            (column < TILE_CELLS).then(|| (column + 1, row)),
            (row > 0).then(|| (column, row - 1)),
            (row < TILE_CELLS).then(|| (column, row + 1)),
        ];
        for (column, row) in neighbours.into_iter().flatten() {
            let index = row * TILE_SAMPLES + column;
            if !visited[index] && mask.classes()[index] == WaterClass::Lake {
                visited[index] = true;
                body.push(index);
            }
        }
    }
    body
}
