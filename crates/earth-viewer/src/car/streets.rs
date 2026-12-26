use std::path::Path;
use std::sync::Arc;

use earth_core::data_file::DataError;
use earth_core::driving::StreetIndex;
use earth_core::tile::TileId;
use earth_core::vector_tiles::StreetStore;

const USUAL_LEVEL: u8 = 14;

pub struct NearStreets {
    store: StreetStore,
    tile: Option<TileId>,
    index: Arc<StreetIndex>,
}

impl NearStreets {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        Ok(Self {
            store: StreetStore::open(regions)?,
            tile: None,
            index: Arc::new(StreetIndex::new(0.0, 0.0, &[])),
        })
    }

    pub fn around(&mut self, latitude: f64, longitude: f64) -> Result<Arc<StreetIndex>, DataError> {
        let level = self
            .store
            .metadata()
            .map(|metadata| metadata.level)
            .next()
            .unwrap_or(USUAL_LEVEL);
        let tile = TileId::containing(level, latitude, longitude);
        if self.tile != Some(tile) {
            let mut streets = Vec::new();
            for south in -1..=1 {
                for east in -1..=1 {
                    if let Some(near) = tile.neighbor(east, south) {
                        streets.extend(self.store.load(near)?.streets);
                    }
                }
            }
            let bounds = tile.bounds();
            let index = StreetIndex::new(bounds.latitude(0.5), bounds.longitude(0.5), &streets);
            self.index = Arc::new(index);
            self.tile = Some(tile);
        }
        Ok(self.index.clone())
    }
}
