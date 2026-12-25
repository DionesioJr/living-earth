use super::Heightfield;
use crate::tile::{TILE_CELLS, TILE_SAMPLES};
use crate::water::{WaterClass, WaterMask};

const UNSURVEYED_WATER_BED_M: i16 = -2;
const LOWEST_SHORE_M: i16 = 2;
const SHORE_CELLS: usize = 8;

impl Heightfield {
    pub(super) fn lower_under_water(&mut self, mask: &WaterMask) {
        for (height, class) in self.samples.iter_mut().zip(mask.classes()) {
            let is_water = matches!(
                class,
                WaterClass::Ocean | WaterClass::River | WaterClass::Lake
            );
            if is_water && *height == 0 {
                *height = UNSURVEYED_WATER_BED_M;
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
