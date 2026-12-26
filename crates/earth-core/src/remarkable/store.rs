use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;

use super::Remarkable;
use crate::data_file::{DataError, read_optional, region_folders};
use crate::tile::TileId;

const DATASET: &str = "remarkable_buildings";
const FILE_NAME: &str = "buildings.json";
const LEVEL: u8 = 14;

#[derive(Deserialize)]
struct RemarkableFile {
    attribution: String,
    buildings: Vec<Remarkable>,
}

#[derive(Debug, Default)]
pub struct RemarkableStore {
    buildings: Vec<Remarkable>,
    replaced: Arc<HashSet<String>>,
    attributions: Vec<String>,
}

impl RemarkableStore {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        let mut store = Self::default();
        let mut replaced = HashSet::new();
        for folder in region_folders(regions, DATASET)? {
            let path = folder.join(FILE_NAME);
            let Some(bytes) = read_optional(&path)? else {
                continue;
            };
            let file: RemarkableFile =
                serde_json::from_slice(&bytes).map_err(|error| DataError::InvalidContent {
                    path,
                    detail: error.to_string(),
                })?;
            for building in &file.buildings {
                replaced.extend(building.replaces.iter().cloned());
            }
            store.buildings.extend(file.buildings);
            store.attributions.push(file.attribution);
        }
        store.replaced = Arc::new(replaced);
        Ok(store)
    }

    pub fn buildings(&self) -> &[Remarkable] {
        &self.buildings
    }

    pub fn replaced(&self) -> Arc<HashSet<String>> {
        self.replaced.clone()
    }

    pub fn attributions(&self) -> impl Iterator<Item = &str> {
        self.attributions.iter().map(String::as_str)
    }

    pub fn covers(&self, tile: TileId) -> bool {
        !self.in_tile(tile).is_empty()
    }

    pub fn in_tile(&self, tile: TileId) -> Vec<&Remarkable> {
        self.buildings
            .iter()
            .filter(|building| {
                let [longitude, latitude] = building.anchor;
                TileId::containing(LEVEL, latitude, longitude) == tile
            })
            .collect()
    }
}
