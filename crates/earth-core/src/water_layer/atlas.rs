use std::path::Path;
use std::sync::OnceLock;

use super::area::Area;
use crate::data_file::DataError;
use crate::vector_tiles::{RiverMetadata, RiverStore, RiverTile};
use crate::water::WaterStore;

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

pub struct WaterAtlas {
    rivers: RiverStore,
    pub(super) masks: WaterStore,
    pub(super) layers: Vec<Layer>,
    credits: Vec<(Option<Area>, String)>,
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
                metadata.levels.iter().map(move |level| Layer {
                    index,
                    level: *level,
                    bounds,
                    features: OnceLock::new(),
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
            let content = self
                .rivers
                .load_everything(layer.index, layer.level)
                .map_err(|error| error.to_string())?;
            Ok(Features {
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
            })
        })
    }
}
