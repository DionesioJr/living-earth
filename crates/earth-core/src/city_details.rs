mod bridges;
mod builder;
mod crossings;
mod edges;
mod floors;
mod hall;
mod hall_port;
mod hall_tower;
mod mesh;
mod props;
mod quay_reach;
mod quays;
mod raised_ground;
mod rope_way;
mod rose;
mod stroke_font;
mod terraces;
mod wires;

use std::path::{Path, PathBuf};

use serde::Deserialize;

pub use builder::DetailVertex;
pub use crossings::StopLines;
pub use floors::lift as floor_lift_m;
pub use mesh::{DetailMesh, DetailPlacement};
pub use props::{PropKind, PropModel, models};
pub use raised_ground::RaisedGround;
pub use wires::WireVertex;

use crate::data_file::{DataError, inflate, open_layers, read_optional, region_folders};
use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, encoding_problem};

const LARGEST_TILE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FloorKind {
    Urban,
    Plaza,
    MarcoZero,
    Paver,
    Sett,
    Lawn,
    Bed,
    Earth,
    Sand,
    Rubber,
    Water,
    Deck,
    Court,
    CourtSand,
    CourtGrass,
    Paint,
    WalkConcrete,
    WalkAsphalt,
    WalkPavers,
    WalkStone,
    WalkGravel,
    Portuguese,
    PortuguesePlain,
    PortugueseScrolls,
    Rail,
    SquareBorder,
    Azulejo,
    DiagonalGrey,
    Grooved,
    RosySett,
    Herringbone,
    Causeway,
    Rubble,
    SettFan,
    MosaicArc,
    WetConcrete,
    Shoal,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Floor {
    pub kind: FloorKind,
    #[serde(default)]
    pub order: u8,
    pub rings: Vec<Vec<LongitudeLatitude>>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    Kerb,
    PaintedKerb,
    Rim,
    Fence,
    Wall,
    QuayRail,
    SeaWall,
    WaterLimit,
    RopeFence,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Edge {
    pub kind: EdgeKind,
    pub line: [LongitudeLatitude; 2],
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Rose {
    pub center: LongitudeLatitude,
    pub radius_m: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BridgeStyle {
    Plain,
    Nassau,
    Lattice,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Pier {
    pub point: LongitudeLatitude,
    pub along_m: f64,
    pub width_m: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Bridge {
    pub home: bool,
    pub style: BridgeStyle,
    pub rings: Vec<Vec<LongitudeLatitude>>,
    pub axis: [LongitudeLatitude; 2],
    pub piers: Vec<Pier>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct DetailObject {
    pub kind: PropKind,
    pub point: LongitudeLatitude,
    #[serde(default)]
    pub heading: f64,
    #[serde(default)]
    pub length_m: Option<f64>,
    #[serde(default)]
    pub shelter: bool,
    #[serde(default)]
    pub raise_m: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Crossing {
    pub point: LongitudeLatitude,
    pub heading: f64,
    pub width_m: f64,
    pub length_m: f64,
    pub order: u8,
    #[serde(default)]
    pub stop: StopLines,
    pub patch_m: [f64; 2],
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HallStyle {
    #[default]
    Craft,
    Port,
    Tower,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Hall {
    pub corners: [LongitudeLatitude; 4],
    pub eaves_m: f64,
    pub rise_m: f64,
    #[serde(default)]
    pub style: HallStyle,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Ropeway {
    pub line: [LongitudeLatitude; 2],
    pub heights_m: [f64; 2],
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Terrace {
    pub corners: [LongitudeLatitude; 4],
    pub steps: u8,
    pub rise_m: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct DetailTile {
    pub floors: Vec<Floor>,
    pub quays: Vec<[LongitudeLatitude; 2]>,
    pub roses: Vec<Rose>,
    pub bridges: Vec<Bridge>,
    pub objects: Vec<DetailObject>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub crossings: Vec<Crossing>,
    #[serde(default)]
    pub wires: Vec<[LongitudeLatitude; 2]>,
    #[serde(default)]
    pub halls: Vec<Hall>,
    #[serde(default)]
    pub ropeways: Vec<Ropeway>,
    #[serde(default)]
    pub terraces: Vec<Terrace>,
    #[serde(default)]
    pub nearby_quays: Vec<[LongitudeLatitude; 2]>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DetailMetadata {
    pub attribution: String,
    pub level: u8,
    pub encoding: String,
    pub bounds: [f64; 4],
}

pub struct CityDetailsStore {
    layers: Vec<(PathBuf, DetailMetadata)>,
}

impl DetailTile {
    pub fn every_quay(&self) -> Vec<[LongitudeLatitude; 2]> {
        self.quays
            .iter()
            .chain(&self.nearby_quays)
            .copied()
            .collect()
    }
}

impl DetailMetadata {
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

impl CityDetailsStore {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        Ok(Self {
            layers: open_layers(
                region_folders(regions, "city_details")?,
                |metadata: &DetailMetadata| encoding_problem(&metadata.encoding),
            )?,
        })
    }

    pub fn metadata(&self) -> impl Iterator<Item = &DetailMetadata> {
        self.layers.iter().map(|(_, metadata)| metadata)
    }

    pub fn covers(&self, tile: TileId) -> bool {
        self.metadata().any(|metadata| metadata.touches(tile))
    }

    pub fn load(&self, tile: TileId) -> Result<DetailTile, DataError> {
        let mut merged = DetailTile::default();
        for (folder, metadata) in &self.layers {
            if metadata.touches(tile)
                && let Some(found) = read_detail_tile(folder, tile)?
            {
                merged.floors.extend(found.floors);
                merged.quays.extend(found.quays);
                merged.roses.extend(found.roses);
                merged.bridges.extend(found.bridges);
                merged.objects.extend(found.objects);
                merged.edges.extend(found.edges);
                merged.crossings.extend(found.crossings);
                merged.wires.extend(found.wires);
                merged.halls.extend(found.halls);
                merged.ropeways.extend(found.ropeways);
                merged.terraces.extend(found.terraces);
                merged.nearby_quays.extend(found.nearby_quays);
            }
        }
        Ok(merged)
    }
}

fn read_detail_tile(folder: &Path, tile: TileId) -> Result<Option<DetailTile>, DataError> {
    let path = folder
        .join(tile.x.to_string())
        .join(format!("{}.bin", tile.y));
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
