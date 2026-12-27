use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::data_file::{DataError, open_layers};
use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, encoding_problem, numbered_entries, read_tile};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorldPlaceKind {
    Continent,
    Country,
    Territory,
    State,
    City,
    Town,
    Ocean,
    Sea,
    Gulf,
    Bay,
    Strait,
    Lagoon,
    Fjord,
    Village,
    Neighbourhood,
    Peak,
    Island,
    Park,
    Airport,
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct WorldPlace {
    pub name: String,
    pub kind: WorldPlaceKind,
    pub rank: u32,
    pub point: LongitudeLatitude,
}

#[derive(Deserialize)]
struct PlaceTile {
    places: Vec<WorldPlace>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PlaceMetadata {
    pub attribution: String,
    pub encoding: String,
    pub levels: Vec<u8>,
    #[serde(default)]
    pub local_level: Option<u8>,
}

pub struct PlaceStore {
    layer: Option<(PathBuf, PlaceMetadata)>,
}

impl PlaceStore {
    pub fn open(folder: &Path) -> Result<Self, DataError> {
        let layers = open_layers(vec![folder.to_path_buf()], |metadata: &PlaceMetadata| {
            encoding_problem(&metadata.encoding)
        })?;
        Ok(Self {
            layer: layers.into_iter().next(),
        })
    }

    pub fn metadata(&self) -> Option<&PlaceMetadata> {
        self.layer.as_ref().map(|(_, metadata)| metadata)
    }

    pub fn load_tile(&self, tile: TileId) -> Result<Vec<WorldPlace>, DataError> {
        let Some((folder, _)) = &self.layer else {
            return Ok(Vec::new());
        };
        let folder = folder.join("local").join(tile.level.to_string());
        let found = read_tile::<PlaceTile>(&folder, tile)?;
        Ok(found.map_or_else(Vec::new, |tile| tile.places))
    }

    pub fn load_level(&self, level: u8) -> Result<Vec<WorldPlace>, DataError> {
        let mut places = Vec::new();
        let Some((folder, _)) = &self.layer else {
            return Ok(places);
        };
        let folder = folder.join(level.to_string());
        for x in numbered_entries(&folder)? {
            for y in numbered_entries(&folder.join(x.to_string()))? {
                if let Some(found) = read_tile::<PlaceTile>(&folder, TileId::new(level, x, y))? {
                    places.extend(found.places);
                }
            }
        }
        Ok(places)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};

    #[test]
    fn reads_every_place_of_a_level() {
        let folder = Folder::new();
        folder.write(
            "metadata.json",
            br#"{"attribution":"a","encoding":"zlib-json","levels":[3]}"#,
        );
        let tile = br#"{"places":[
            {"id":1,"name":"Recife","kind":"city","rank":5,"population":1,"country":"BR","point":[-34.9,-8.05]},
            {"id":2,"name":"Pico","kind":"volcano","rank":4,"population":null,"country":null,"point":[-32.4,-3.8]}]}"#;
        folder.write("3/6/4.bin", &deflate(tile));
        let store = PlaceStore::open(&folder.0).unwrap();
        let places = store.load_level(3).unwrap();
        assert_eq!(places[0].name, "Recife");
        assert_eq!(places[0].kind, WorldPlaceKind::City);
        assert_eq!(places[1].kind, WorldPlaceKind::Other);
        assert!(store.load_level(5).unwrap().is_empty());
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_places_have_recife_and_brazil() {
        let store = PlaceStore::open(&real_data().join("places")).unwrap();
        let levels = store.metadata().unwrap().levels.clone();
        let places: Vec<WorldPlace> = levels
            .iter()
            .flat_map(|level| store.load_level(*level).unwrap())
            .collect();
        assert!(places.len() > 70_000);
        for name in ["Recife", "Brasil", "Oceano Atlântico"] {
            assert!(places.iter().any(|place| place.name == name), "{name}");
        }
    }
}
