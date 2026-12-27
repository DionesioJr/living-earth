use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use super::area::Area;
use crate::data_file::DataError;
use crate::tile::TileId;
use crate::vector_tiles::{RiverMetadata, RiverStore, RiverTile};
use crate::water::WaterStore;

const CACHED_TILES: usize = 48;

pub(super) struct Features {
    pub(super) content: RiverTile,
    pub(super) lines: Vec<Area>,
    pub(super) areas: Vec<Area>,
}

pub(super) struct Layer {
    index: usize,
    pub(super) level: u8,
    pub(super) bounds: Option<Area>,
    features: OnceLock<Result<Features, String>>,
}

pub(super) struct TiledLayer {
    index: usize,
    pub(super) level: u8,
}

type CachedTile = (usize, TileId);

#[derive(Default)]
struct Cache {
    found: HashMap<CachedTile, Arc<Features>>,
    order: VecDeque<CachedTile>,
}

pub struct WaterAtlas {
    rivers: RiverStore,
    pub(super) masks: WaterStore,
    pub(super) layers: Vec<Layer>,
    pub(super) tiled: Vec<TiledLayer>,
    cache: Mutex<Cache>,
    credits: Vec<(Option<Area>, String)>,
}

impl Features {
    fn of(content: RiverTile) -> Self {
        Self {
            lines: content
                .rivers
                .iter()
                .map(|river| Area::of(&river.points))
                .collect(),
            areas: content
                .areas
                .iter()
                .map(|area| Area::of(area.rings.first().map_or(&[], Vec::as_slice)))
                .collect(),
            content,
        }
    }
}

impl WaterAtlas {
    pub fn open(rivers: &Path, masks: &Path, regions: &Path) -> Result<Self, DataError> {
        let rivers = RiverStore::open(rivers, regions)?;
        let masks = WaterStore::open(masks, regions)?;
        let area = |metadata: &RiverMetadata| {
            metadata.bounds.map(|[west, south, east, north]| Area {
                west,
                south,
                east,
                north,
            })
        };
        let layers = rivers
            .metadata()
            .enumerate()
            .flat_map(|(index, metadata)| {
                let bounds = area(metadata);
                metadata
                    .levels
                    .iter()
                    .filter(|level| !metadata.tiled_levels.contains(level))
                    .map(move |level| Layer {
                        index,
                        level: *level,
                        bounds,
                        features: OnceLock::new(),
                    })
            })
            .collect();
        let tiled = rivers
            .metadata()
            .enumerate()
            .filter(|(_, metadata)| metadata.bounds.is_none())
            .flat_map(|(index, metadata)| {
                let levels = metadata.tiled_levels.iter();
                levels.map(move |level| TiledLayer {
                    index,
                    level: *level,
                })
            })
            .collect();
        let credits = rivers
            .metadata()
            .map(|metadata| (area(metadata), metadata.attribution.clone()))
            .chain(
                masks
                    .metadata()
                    .map(|metadata| (None, metadata.attribution.clone())),
            )
            .collect();
        Ok(Self {
            rivers,
            masks,
            layers,
            tiled,
            cache: Mutex::default(),
            credits,
        })
    }

    pub fn empty() -> Result<Self, DataError> {
        let nowhere = Path::new("");
        Self::open(nowhere, nowhere, nowhere)
    }

    pub fn credits(&self, latitude: f64, longitude: f64) -> Vec<&str> {
        let mut found: Vec<&str> = self
            .credits
            .iter()
            .filter(|(area, _)| area.is_none_or(|area| area.contains(latitude, longitude)))
            .map(|(_, text)| text.as_str())
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    pub(super) fn features<'a>(&self, layer: &'a Layer) -> &'a Result<Features, String> {
        layer.features.get_or_init(|| {
            self.rivers
                .load_everything(layer.index, layer.level)
                .map(Features::of)
                .map_err(|error| error.to_string())
        })
    }

    pub(super) fn tile_features(
        &self,
        layer: &TiledLayer,
        tile: TileId,
    ) -> Result<Arc<Features>, DataError> {
        let key = (layer.index, tile);
        let lock = || self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = lock().found.get(&key) {
            return Ok(found.clone());
        }
        let loaded = Arc::new(Features::of(self.rivers.load_layer(layer.index, tile)?));
        let mut cache = lock();
        if cache.found.insert(key, loaded.clone()).is_none() {
            cache.order.push_back(key);
        }
        while cache.order.len() > CACHED_TILES {
            if let Some(oldest) = cache.order.pop_front() {
                cache.found.remove(&oldest);
            }
        }
        Ok(loaded)
    }
}
