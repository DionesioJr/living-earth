use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use earth_core::tile::TileId;
use earth_core::water_layer::{WaterAtlas, WaterImage};

const LEVEL: u8 = 14;
const KEPT_TILES: usize = 6;
const WET_FROM: u8 = 128;

#[derive(Default)]
pub struct WaterMap {
    painted: RefCell<HashMap<TileId, Arc<WaterImage>>>,
}

impl WaterMap {
    pub fn is_water(&self, atlas: &WaterAtlas, latitude: f64, longitude: f64) -> bool {
        let tile = TileId::containing(LEVEL, latitude, longitude);
        let mut painted = self.painted.borrow_mut();
        if painted.len() >= KEPT_TILES && !painted.contains_key(&tile) {
            painted.clear();
        }
        let image = painted
            .entry(tile)
            .or_insert_with(|| Arc::new(atlas.paint(tile).image));
        let (column, row) = tile.bounds().fractions(latitude, longitude);
        let texel =
            |fraction: f64| ((fraction * image.size as f64).max(0.0) as usize).min(image.size - 1);
        let at = (texel(row) * image.size + texel(column)) * 2;
        let [inland, sea] = [image.mips[0][at], image.mips[0][at + 1]];
        inland >= WET_FROM || sea > 200
    }
}
