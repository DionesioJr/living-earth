use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::data_file::{DataError, inflate, open_layers, read_optional, region_folders};
use crate::geodesy::Geodetic;
use crate::tile::TileId;

const LARGEST_TILE_BYTES: usize = 64 << 20;
const LARGEST_WIDTH_OVER_DEFAULT: f64 = 3.0;
const NARROWEST_LANE_M: f64 = 2.7;
const MOST_LANES: u8 = 7;
const DUPLICATE_PLACE_DISTANCE_M: f64 = 2_000.0;

pub type LongitudeLatitude = [f64; 2];

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StreetClass {
    Motorway,
    MotorwayLink,
    Trunk,
    TrunkLink,
    Primary,
    PrimaryLink,
    Secondary,
    SecondaryLink,
    Tertiary,
    TertiaryLink,
    Unclassified,
    Residential,
    LivingStreet,
    Service,
    Busway,
    Pedestrian,
    Track,
    Path,
    Cycleway,
    #[serde(other)]
    Road,
}

impl StreetClass {
    pub fn default_width_m(self) -> f64 {
        match self {
            Self::Motorway | Self::Trunk => 11.0,
            Self::Primary => 10.0,
            Self::Secondary => 9.0,
            Self::Tertiary => 8.0,
            Self::Unclassified | Self::Residential | Self::Road | Self::Busway => 7.0,
            Self::MotorwayLink | Self::TrunkLink => 6.0,
            Self::PrimaryLink | Self::SecondaryLink | Self::TertiaryLink => 5.5,
            Self::LivingStreet | Self::Pedestrian => 5.0,
            Self::Service => 4.5,
            Self::Track => 3.5,
            Self::Cycleway => 2.5,
            Self::Path => 1.5,
        }
    }

    pub fn draw_order(self) -> u8 {
        match self {
            Self::Path => 0,
            Self::Track => 1,
            Self::Cycleway => 2,
            Self::Pedestrian => 3,
            Self::Service => 4,
            Self::LivingStreet => 5,
            Self::Road | Self::Unclassified | Self::Residential => 6,
            Self::Busway => 7,
            Self::TertiaryLink => 8,
            Self::Tertiary => 9,
            Self::SecondaryLink => 10,
            Self::Secondary => 11,
            Self::PrimaryLink => 12,
            Self::Primary => 13,
            Self::TrunkLink => 14,
            Self::Trunk => 15,
            Self::MotorwayLink => 16,
            Self::Motorway => 17,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Sidewalk {
    Left,
    Right,
    Both,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CycleLane {
    Lane,
    Track,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct StreetMarks {
    pub paint_from_m: Option<f64>,
    pub lanes: Option<u8>,
    pub lanes_forward: Option<u8>,
    pub lanes_backward: Option<u8>,
    pub turn_lanes: Option<String>,
    pub sidewalk: Option<Sidewalk>,
    pub surface: Option<String>,
    pub surface_estimated: bool,
    pub smoothness: Option<String>,
    pub cycle_left: Option<CycleLane>,
    pub cycle_right: Option<CycleLane>,
    pub outskirts: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Street {
    pub id: i64,
    pub name: Option<String>,
    pub class: StreetClass,
    pub bridge: bool,
    pub tunnel: bool,
    pub oneway: bool,
    pub layer: i32,
    #[serde(rename = "width")]
    pub source_width_m: Option<f64>,
    pub points: Vec<LongitudeLatitude>,
    #[serde(default)]
    pub marks: StreetMarks,
    #[serde(default)]
    pub axis: Vec<[f64; 5]>,
    #[serde(default)]
    pub before: Option<LongitudeLatitude>,
    #[serde(default)]
    pub after: Option<LongitudeLatitude>,
}

impl Street {
    pub fn width_m(&self) -> f64 {
        let default = self.class.default_width_m();
        let for_lanes = self.lane_counts().map_or(0.0, |(forward, backward)| {
            f64::from(forward + backward) * NARROWEST_LANE_M
        });
        self.source_width_m
            .filter(|width| *width > 0.0 && *width <= default * LARGEST_WIDTH_OVER_DEFAULT)
            .unwrap_or(default.max(for_lanes))
    }

    pub fn lane_counts(&self) -> Option<(u8, u8)> {
        let marks = &self.marks;
        let (forward, backward) = if self.oneway {
            (marks.lanes?, 0)
        } else {
            match (marks.lanes, marks.lanes_forward, marks.lanes_backward) {
                (None, Some(forward), Some(backward)) => (forward, backward),
                (Some(all), Some(forward), Some(backward)) => {
                    (forward.checked_add(backward)? == all).then_some((forward, backward))?
                }
                (Some(all), Some(forward), None) => (forward, all.checked_sub(forward)?),
                (Some(all), None, Some(backward)) => (all.checked_sub(backward)?, backward),
                (Some(all), None, None) if all % 2 == 0 => (all / 2, all / 2),
                _ => return None,
            }
        };
        let is_plausible = forward > 0
            && (self.oneway || backward > 0)
            && forward.saturating_add(backward) <= MOST_LANES;
        is_plausible.then_some((forward, backward))
    }
}

pub fn sort_by_draw_order(streets: &mut [Street]) {
    streets.sort_by_key(|street| (street.layer, street.class.draw_order()));
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    City,
    Town,
    Village,
    Suburb,
    Quarter,
    Neighbourhood,
    Hamlet,
    Aerodrome,
    Beach,
    Peak,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Place {
    pub id: i64,
    pub name: String,
    pub kind: PlaceKind,
    pub point: LongitudeLatitude,
}

pub fn remove_duplicate_places(mut places: Vec<Place>) -> Vec<Place> {
    places.sort_by_key(|place| (place.kind, place.id));
    let mut kept_positions: HashMap<String, Vec<_>> = HashMap::new();
    places.retain(|place| {
        let [longitude, latitude] = place.point;
        let position = Geodetic::new(latitude, longitude, 0.0).to_ecef();
        let namesakes = kept_positions.entry(place.name.clone()).or_default();
        let is_new = namesakes
            .iter()
            .all(|kept| position.distance(*kept) >= DUPLICATE_PLACE_DISTANCE_M);
        if is_new {
            namesakes.push(position);
        }
        is_new
    });
    places
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct StreetTile {
    pub streets: Vec<Street>,
    pub places: Vec<Place>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct River {
    pub id: i64,
    pub name: Option<String>,
    pub class: String,
    pub rank: u32,
    pub points: Vec<LongitudeLatitude>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct WaterArea {
    pub id: i64,
    pub name: Option<String>,
    pub class: String,
    pub rings: Vec<Vec<LongitudeLatitude>>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct RiverTile {
    pub rivers: Vec<River>,
    pub areas: Vec<WaterArea>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct StreetMetadata {
    pub source: String,
    pub attribution: String,
    pub license: String,
    pub level: u8,
    pub encoding: String,
    #[serde(default)]
    pub bounds: Option<[f64; 4]>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RiverMetadata {
    pub source: String,
    pub attribution: String,
    pub license: String,
    pub levels: Vec<u8>,
    #[serde(default)]
    pub tiled_levels: Vec<u8>,
    pub encoding: String,
    #[serde(default)]
    pub bounds: Option<[f64; 4]>,
}

pub(crate) fn encoding_problem(encoding: &str) -> Option<String> {
    (encoding != "zlib-json").then(|| format!("codificação desconhecida: {encoding}"))
}

pub struct StreetStore {
    layers: Vec<(PathBuf, StreetMetadata)>,
}

impl StreetMetadata {
    pub fn contains(&self, latitude: f64, longitude: f64) -> bool {
        self.bounds.is_none_or(|[west, south, east, north]| {
            (west..=east).contains(&longitude) && (south..=north).contains(&latitude)
        })
    }

    fn touches(&self, tile: TileId) -> bool {
        let area = tile.bounds();
        tile.level == self.level
            && self.bounds.is_none_or(|[west, south, east, north]| {
                west < area.east() && area.west < east && south < area.north && area.south() < north
            })
    }
}

impl StreetStore {
    pub fn covers(&self, tile: TileId) -> bool {
        self.metadata().any(|metadata| metadata.touches(tile))
    }

    pub fn open(regions: &Path) -> Result<Self, DataError> {
        Ok(Self {
            layers: open_layers(
                region_folders(regions, "streets")?,
                |metadata: &StreetMetadata| encoding_problem(&metadata.encoding),
            )?,
        })
    }

    pub fn metadata(&self) -> impl Iterator<Item = &StreetMetadata> {
        self.layers.iter().map(|(_, metadata)| metadata)
    }

    pub fn load(&self, tile: TileId) -> Result<StreetTile, DataError> {
        let mut merged = StreetTile::default();
        for (folder, metadata) in &self.layers {
            if metadata.level == tile.level
                && let Some(found) = read_tile::<StreetTile>(folder, tile)?
            {
                merged.streets.extend(found.streets);
                merged.places.extend(found.places);
            }
        }
        Ok(merged)
    }
}

pub struct RiverStore {
    layers: Vec<(PathBuf, RiverMetadata)>,
}

impl RiverStore {
    pub fn open(global: &Path, regions: &Path) -> Result<Self, DataError> {
        let mut folders = vec![global.to_path_buf()];
        folders.extend(region_folders(regions, "rivers")?);
        Ok(Self {
            layers: open_layers(folders, |metadata: &RiverMetadata| {
                encoding_problem(&metadata.encoding)
            })?,
        })
    }

    pub fn metadata(&self) -> impl Iterator<Item = &RiverMetadata> {
        self.layers.iter().map(|(_, metadata)| metadata)
    }

    pub fn load(&self, tile: TileId) -> Result<RiverTile, DataError> {
        let mut merged = RiverTile::default();
        for (folder, metadata) in &self.layers {
            let level_folder = folder.join(tile.level.to_string());
            if metadata.levels.contains(&tile.level)
                && let Some(found) = read_tile::<RiverTile>(&level_folder, tile)?
            {
                merged.rivers.extend(found.rivers);
                merged.areas.extend(found.areas);
            }
        }
        Ok(merged)
    }

    pub fn load_layer(&self, layer: usize, tile: TileId) -> Result<RiverTile, DataError> {
        let found = match self.layers.get(layer) {
            Some((folder, _)) => read_tile(&folder.join(tile.level.to_string()), tile)?,
            None => None,
        };
        Ok(found.unwrap_or_default())
    }

    pub fn load_everything(&self, layer: usize, level: u8) -> Result<RiverTile, DataError> {
        let mut merged = RiverTile::default();
        let Some((folder, _)) = self.layers.get(layer) else {
            return Ok(merged);
        };
        let level_folder = folder.join(level.to_string());
        for x in numbered_entries(&level_folder)? {
            for y in numbered_entries(&level_folder.join(x.to_string()))? {
                let tile = TileId::new(level, x, y);
                if let Some(found) = read_tile::<RiverTile>(&level_folder, tile)? {
                    merged.rivers.extend(found.rivers);
                    merged.areas.extend(found.areas);
                }
            }
        }
        Ok(merged)
    }
}

pub(crate) fn numbered_entries(folder: &Path) -> Result<Vec<u32>, DataError> {
    let failure = |error: std::io::Error| DataError::Read {
        path: folder.to_path_buf(),
        detail: error.to_string(),
    };
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(failure(error)),
    };
    let mut numbers = Vec::new();
    for entry in entries {
        let name = entry.map_err(failure)?.file_name();
        let stem = Path::new(&name).file_stem().and_then(|stem| stem.to_str());
        numbers.extend(stem.and_then(|stem| stem.parse::<u32>().ok()));
    }
    numbers.sort_unstable();
    Ok(numbers)
}

pub(crate) fn read_tile<T: DeserializeOwned>(
    folder: &Path,
    tile: TileId,
) -> Result<Option<T>, DataError> {
    let path = folder.join(format!("{}/{}.bin", tile.x, tile.y));
    let Some(bytes) = read_optional(&path)? else {
        return Ok(None);
    };
    inflate(&bytes, LARGEST_TILE_BYTES)
        .and_then(|json| serde_json::from_slice(&json).map_err(|error| error.to_string()))
        .map(Some)
        .map_err(|detail| DataError::InvalidContent { path, detail })
}

#[cfg(test)]
mod tests;
