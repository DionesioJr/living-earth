use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::data_file::{DataError, inflate, open_layers, read_optional, region_folders};
use crate::geodesy::Geodetic;
use crate::tile::TileId;

const LARGEST_TILE_BYTES: usize = 64 << 20;
const LARGEST_WIDTH_OVER_DEFAULT: f64 = 3.0;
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
}

impl Street {
    pub fn width_m(&self) -> f64 {
        let default = self.class.default_width_m();
        self.source_width_m
            .filter(|width| *width > 0.0 && *width <= default * LARGEST_WIDTH_OVER_DEFAULT)
            .unwrap_or(default)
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
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};

    const STREETS: &str = r#"{"streets":[
        {"id":174874801,"name":"Avenida Boa Viagem","class":"primary","bridge":false,"tunnel":false,"oneway":true,"layer":0,"width":null,"points":[[-34.9,-8.12],[-34.89,-8.11]]},
        {"id":2,"name":null,"class":"service","bridge":true,"tunnel":false,"oneway":false,"layer":1,"width":170.0,"points":[[-34.9,-8.12],[-34.89,-8.11]]},
        {"id":3,"name":null,"class":"novidade","bridge":false,"tunnel":false,"oneway":false,"layer":0,"width":4.0,"points":[[-34.9,-8.12],[-34.89,-8.11]]}
    ],"places":[{"id":9,"name":"Boa Viagem","kind":"suburb","point":[-34.9033955,-8.1235027]}]}"#;
    const RIVERS: &str = r#"{"rivers":[{"id":1,"name":"Rio Capibaribe","class":"river","rank":1,"points":[[-34.9,-8.05],[-34.89,-8.06]]}],
        "areas":[{"id":2,"name":null,"class":"lake","rings":[[[-34.9,-8.0],[-34.8,-8.0],[-34.8,-8.1],[-34.9,-8.0]]]}]}"#;

    fn place(id: i64, name: &str, kind: PlaceKind, longitude: f64) -> Place {
        Place {
            id,
            name: name.to_owned(),
            kind,
            point: [longitude, 0.0],
        }
    }

    fn write_streets(folder: &Folder, content: &[u8]) -> TileId {
        let tile = TileId::containing(14, -8.119, -34.898);
        folder.write(
            "recife/streets/metadata.json",
            br#"{"source":"s","attribution":"a","license":"l","level":14,"encoding":"zlib-json"}"#,
        );
        folder.write(
            &format!("recife/streets/{}/{}.bin", tile.x, tile.y),
            content,
        );
        tile
    }

    #[test]
    fn reads_streets_and_places() {
        let folder = Folder::new();
        let tile = write_streets(&folder, &deflate(STREETS.as_bytes()));
        let store = StreetStore::open(&folder.0).unwrap();
        let mut content = store.load(tile).unwrap();
        let widths: Vec<f64> = content.streets.iter().map(Street::width_m).collect();
        assert_eq!(widths, [10.0, 4.5, 4.0]);
        assert_eq!(content.streets[2].class, StreetClass::Road);
        assert_eq!(content.places[0].kind, PlaceKind::Suburb);
        sort_by_draw_order(&mut content.streets);
        let ids: Vec<i64> = content.streets.iter().map(|street| street.id).collect();
        assert_eq!(ids, [3, 174874801, 2]);
        let empty = store.load(tile.neighbor(1, 0).unwrap()).unwrap();
        assert_eq!(empty, StreetTile::default());
    }

    #[test]
    fn reads_global_and_regional_rivers() {
        let folder = Folder::new();
        let content = deflate(RIVERS.as_bytes());
        for (name, level) in [("rivers", 3), ("regions/recife/rivers", 14)] {
            let tile = TileId::containing(level, -8.05, -34.9);
            folder.write(
                &format!("{name}/metadata.json"),
                format!(
                    r#"{{"source":"s","attribution":"a","license":"l","levels":[{level}],"encoding":"zlib-json"}}"#
                )
                .as_bytes(),
            );
            folder.write(
                &format!("{name}/{level}/{}/{}.bin", tile.x, tile.y),
                &content,
            );
        }
        let store = RiverStore::open(&folder.0.join("rivers"), &folder.0.join("regions")).unwrap();
        for level in [3, 14] {
            let tile = store.load(TileId::containing(level, -8.05, -34.9)).unwrap();
            assert_eq!(tile.rivers[0].name.as_deref(), Some("Rio Capibaribe"));
            assert_eq!(tile.areas[0].rings[0].len(), 4);
        }
        let absent = store.load(TileId::containing(6, -8.05, -34.9)).unwrap();
        assert_eq!(absent, RiverTile::default());
    }

    #[test]
    fn corrupt_tiles_are_typed_errors() {
        let folder = Folder::new();
        let tile = write_streets(&folder, &deflate(b"{\"streets\":"));
        let store = StreetStore::open(&folder.0).unwrap();
        assert!(matches!(
            store.load(tile),
            Err(DataError::InvalidContent { .. })
        ));
    }

    #[test]
    fn duplicate_places_closer_than_two_kilometres_are_removed() {
        let two_kilometres = 2_000.0 / 111_319.49;
        let kept = remove_duplicate_places(vec![
            place(1, "Centro", PlaceKind::Neighbourhood, 0.0),
            place(2, "Centro", PlaceKind::Suburb, two_kilometres * 0.99),
            place(3, "Centro", PlaceKind::Suburb, two_kilometres * 2.0),
            place(4, "Pina", PlaceKind::Suburb, 0.0),
        ]);
        let ids: Vec<i64> = kept.iter().map(|place| place.id).collect();
        assert_eq!(ids, [2, 3, 4]);
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_tiles_have_avenida_boa_viagem_and_the_capibaribe() {
        let data = real_data();
        let streets = StreetStore::open(&data.join("regions")).unwrap();
        let tile = streets
            .load(TileId::containing(14, -8.119, -34.898))
            .unwrap();
        let avenue = tile
            .streets
            .iter()
            .find(|street| street.name.as_deref() == Some("Avenida Boa Viagem"))
            .unwrap();
        assert_eq!(avenue.class, StreetClass::Primary);
        assert_eq!(avenue.width_m(), 10.0);

        let rivers = RiverStore::open(&data.join("rivers"), &data.join("regions")).unwrap();
        let tile = rivers.load(TileId::new(14, 13161, 8906)).unwrap();
        assert!(
            tile.rivers
                .iter()
                .any(|river| river.name.as_deref() == Some("Rio Capibaribe"))
        );
        let world = rivers.load(TileId::containing(3, -3.0, -60.0)).unwrap();
        let names: Vec<_> = world
            .rivers
            .iter()
            .filter_map(|r| r.name.as_deref())
            .collect();
        assert!(
            names.iter().any(|name| name.contains("Amazonas")),
            "{names:?}"
        );
    }
}
