mod builder;
mod lineside;
mod mesh;
mod stations;
mod track;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;

pub use builder::RailVertex;
pub use mesh::{RailwayDetail, RailwayMesh};

use crate::data_file::{DataError, inflate, open_layers, read_optional, region_folders};
use crate::tile::TileId;
use crate::vector_tiles::encoding_problem;

const LARGEST_TILE_BYTES: usize = 32 * 1024 * 1024;

pub type Spot = [f64; 5];

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Rail,
    Subway,
    LightRail,
    Tram,
    Disused,
    Abandoned,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Power {
    Wire,
    Third,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Bed {
    Ballast,
    Crossing,
    Deck,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Track {
    pub kind: TrackKind,
    pub gauge: f64,
    pub power: Option<Power>,
    pub bed: Bed,
    pub points: Vec<Spot>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Mast {
    pub place: Spot,
    pub heading: f64,
    pub reach: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Support {
    pub place: Spot,
    pub heading: f64,
    pub width: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Platform {
    pub ring: Vec<Spot>,
    pub height: f64,
    pub edges: Vec<[Spot; 2]>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Roof {
    pub ring: Vec<Spot>,
    pub height: f64,
    pub floor: f64,
    pub posts: Vec<Spot>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct House {
    pub ring: Vec<Spot>,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WallKind {
    Wall,
    Fence,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Wall {
    pub kind: WallKind,
    pub height: f64,
    pub points: Vec<Spot>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RailwayTile {
    pub spans: Vec<[f64; 4]>,
    pub tracks: Vec<Track>,
    pub masts: Vec<Mast>,
    pub piers: Vec<Support>,
    pub portals: Vec<Support>,
    pub platforms: Vec<Platform>,
    pub roofs: Vec<Roof>,
    pub houses: Vec<House>,
    pub walls: Vec<Wall>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RailwayMetadata {
    pub attribution: String,
    pub level: u8,
    pub encoding: String,
    pub bounds: [f64; 4],
    #[serde(default)]
    pub replaced_buildings: Vec<String>,
}

pub struct RailwayStore {
    layers: Vec<(PathBuf, RailwayMetadata)>,
}

impl RailwayMetadata {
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
}

impl RailwayStore {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        Ok(Self {
            layers: open_layers(
                region_folders(regions, "railways")?,
                |metadata: &RailwayMetadata| encoding_problem(&metadata.encoding),
            )?,
        })
    }

    pub fn metadata(&self) -> impl Iterator<Item = &RailwayMetadata> {
        self.layers.iter().map(|(_, metadata)| metadata)
    }

    pub fn replaced_with(&self, others: &HashSet<String>) -> Arc<HashSet<String>> {
        let own = self
            .metadata()
            .flat_map(|metadata| metadata.replaced_buildings.iter());
        Arc::new(others.iter().chain(own).cloned().collect())
    }

    pub fn covers(&self, tile: TileId) -> bool {
        self.layers
            .iter()
            .any(|(folder, metadata)| metadata.touches(tile) && tile_path(folder, tile).is_file())
    }

    pub fn load(&self, tile: TileId) -> Result<Vec<RailwayTile>, DataError> {
        let mut found = Vec::new();
        for (folder, metadata) in &self.layers {
            if metadata.touches(tile) {
                found.extend(read_railway_tile(folder, tile)?);
            }
        }
        Ok(found)
    }
}

fn tile_path(folder: &Path, tile: TileId) -> PathBuf {
    folder
        .join(tile.x.to_string())
        .join(format!("{}.bin", tile.y))
}

fn read_railway_tile(folder: &Path, tile: TileId) -> Result<Option<RailwayTile>, DataError> {
    let path = tile_path(folder, tile);
    let Some(bytes) = read_optional(&path)? else {
        return Ok(None);
    };
    inflate(&bytes, LARGEST_TILE_BYTES)
        .and_then(|raw| serde_json::from_slice(&raw).map_err(|error| error.to_string()))
        .map(Some)
        .map_err(|detail| DataError::InvalidContent { path, detail })
}

#[cfg(test)]
mod tests;
