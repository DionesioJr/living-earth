use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{GRID_BYTES, GRID_CELLS, Paving, PavingSources, VegetationGrid};
use crate::buildings::BuildingStore;
use crate::city_details::CityDetailsStore;
use crate::data_file::{
    DataError, inflate_exact, open_layers, parse_metadata, read_optional, region_folders,
};
use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, StreetStore};

const PLANES: [&str; 3] = ["kind", "height_m", "height_source"];
const PALMS_FILE: &str = "palms.json";
const HERITAGE_FILE: &str = "heritage.json";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HeightOrigin {
    Model,
    Unknown,
}

#[derive(Clone, Debug, Deserialize)]
pub struct VegetationMetadata {
    pub attribution: String,
    pub level: u8,
    pub encoding: String,
    pub tile_cells: usize,
    pub planes: Vec<String>,
    pub height_origin: HeightOrigin,
    pub bounds: [f64; 4],
}

pub struct VegetationStore {
    layers: Vec<(PathBuf, VegetationMetadata)>,
    palms: Vec<Palm>,
    streets: StreetStore,
    details: CityDetailsStore,
    buildings: BuildingStore,
    centre: Vec<Vec<LongitudeLatitude>>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Palm {
    pub latitude: f64,
    pub longitude: f64,
    pub height_m: Option<f64>,
    pub crown_m: Option<f64>,
}

#[derive(Deserialize)]
struct HeritageZones {
    zones: Vec<Vec<LongitudeLatitude>>,
}

fn centre_zones(regions: &Path) -> Result<Vec<Vec<LongitudeLatitude>>, DataError> {
    let mut zones = Vec::new();
    for folder in region_folders(regions, "city_details")? {
        let path = folder.join(HERITAGE_FILE);
        if let Some(content) = read_optional(&path)? {
            let found: HeritageZones = parse_metadata(&path, &content, |_| None)?;
            zones.extend(found.zones);
        }
    }
    Ok(zones)
}

#[derive(Deserialize)]
struct PalmFile {
    attribution: String,
    palms: Vec<Palm>,
}

impl VegetationMetadata {
    pub fn contains(&self, latitude: f64, longitude: f64) -> bool {
        let [west, south, east, north] = self.bounds;
        (west..=east).contains(&longitude) && (south..=north).contains(&latitude)
    }

    fn touches(&self, tile: TileId) -> bool {
        let [west, south, east, north] = self.bounds;
        let area = tile.bounds();
        tile.level == self.level
            && west < area.east()
            && area.west < east
            && south < area.north
            && area.south() < north
    }

    fn problem(&self) -> Option<String> {
        if self.encoding != "zlib-u8" {
            return Some(format!("codificação desconhecida: {}", self.encoding));
        }
        if self.tile_cells != GRID_CELLS || self.planes != PLANES {
            return Some("grade de vegetação em formato desconhecido".to_owned());
        }
        None
    }
}

impl VegetationStore {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        let mut layers = open_layers(
            region_folders(regions, "vegetation")?,
            VegetationMetadata::problem,
        )?;
        let mut palms = Vec::new();
        for (folder, metadata) in &mut layers {
            let path = folder.join(PALMS_FILE);
            let Some(content) = read_optional(&path)? else {
                continue;
            };
            let file: PalmFile = parse_metadata(&path, &content, |_| None)?;
            metadata.attribution = format!("{}; {}", metadata.attribution, file.attribution);
            palms.extend(file.palms);
        }
        Ok(Self {
            layers,
            palms,
            streets: StreetStore::open(regions)?,
            details: CityDetailsStore::open(regions)?,
            buildings: BuildingStore::open(regions)?,
            centre: centre_zones(regions)?,
        })
    }

    pub fn metadata(&self) -> impl Iterator<Item = &VegetationMetadata> {
        self.layers.iter().map(|(_, metadata)| metadata)
    }

    pub fn covers(&self, tile: TileId) -> bool {
        self.metadata().any(|metadata| metadata.touches(tile))
    }

    pub fn load(&self, tile: TileId) -> Result<Option<VegetationGrid>, DataError> {
        for (folder, metadata) in &self.layers {
            if !metadata.touches(tile) {
                continue;
            }
            let path = folder
                .join(tile.x.to_string())
                .join(format!("{}.bin", tile.y));
            let bounds = tile.bounds();
            let palms: Vec<Palm> = self
                .palms
                .iter()
                .filter(|palm| {
                    (bounds.west..bounds.east()).contains(&palm.longitude)
                        && (bounds.south()..bounds.north).contains(&palm.latitude)
                })
                .copied()
                .collect();
            let Some(compressed) = read_optional(&path)? else {
                if palms.is_empty() {
                    continue;
                }
                return Ok(Some(VegetationGrid {
                    kinds: vec![0; GRID_BYTES],
                    heights: vec![0; GRID_BYTES],
                    palms,
                    paving: None,
                }));
            };
            let mut kinds = inflate_exact(&compressed, GRID_BYTES * PLANES.len())
                .map_err(|detail| DataError::InvalidContent { path, detail })?;
            kinds.truncate(GRID_BYTES * 2);
            let heights = kinds.split_off(GRID_BYTES);
            return Ok(Some(VegetationGrid {
                kinds,
                heights,
                palms,
                paving: self.paving(tile)?,
            }));
        }
        Ok(None)
    }

    fn paving(&self, tile: TileId) -> Result<Option<Paving>, DataError> {
        if !self.details.covers(tile) {
            return Ok(None);
        }
        let details = self.details.load(tile)?;
        let streets = self.streets.load(tile)?.streets;
        let buildings: Vec<_> = if self.buildings.covers(tile) {
            let found = self.buildings.load(tile)?.buildings;
            found.into_iter().map(|building| building.rings).collect()
        } else {
            Vec::new()
        };
        Ok(Paving::build(
            tile,
            &PavingSources {
                details: &details,
                streets: &streets,
                buildings: &buildings,
                centre: &self.centre,
            },
        ))
    }
}
