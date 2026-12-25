use std::path::Path;

use serde::Deserialize;

use crate::data_file::{DataError, inflate, open_layers, read, region_folders};

const FIELDS: usize = 6;
const MAXIMUM_BYTES: usize = 32 * 1024 * 1024;
const ENCODING: &str = "zlib-tsv";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LandmarkKind {
    Sight,
    Hospital,
    Shopping,
    School,
    Square,
    Church,
    Restaurant,
    Shop,
    Hotel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Landmark {
    pub name: String,
    pub area: String,
    pub kind: LandmarkKind,
    pub prominence: u8,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Deserialize)]
struct LandmarkMetadata {
    attribution: String,
    encoding: String,
}

#[derive(Default)]
pub struct Landmarks {
    pub attributions: Vec<String>,
    pub places: Vec<Landmark>,
}

impl LandmarkKind {
    pub fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "landmark" => Self::Sight,
            "hospital" => Self::Hospital,
            "shopping" => Self::Shopping,
            "school" => Self::School,
            "square" => Self::Square,
            "church" => Self::Church,
            "restaurant" => Self::Restaurant,
            "shop" => Self::Shop,
            "hotel" => Self::Hotel,
            _ => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Sight => "ponto turístico",
            Self::Hospital => "hospital",
            Self::Shopping => "shopping",
            Self::School => "ensino",
            Self::Square => "praça ou parque",
            Self::Church => "igreja ou templo",
            Self::Restaurant => "restaurante",
            Self::Shop => "loja",
            Self::Hotel => "hotel",
        }
    }
}

impl Landmarks {
    pub fn load(regions: &Path) -> Result<Self, DataError> {
        let folders = region_folders(regions, "landmarks")?;
        let layers = open_layers(folders, |metadata: &LandmarkMetadata| {
            (metadata.encoding != ENCODING)
                .then(|| format!("codificação desconhecida: {}", metadata.encoding))
        })?;
        let mut landmarks = Self::default();
        for (folder, metadata) in layers {
            let path = folder.join("places.bin");
            let invalid = |detail| DataError::InvalidContent {
                path: path.clone(),
                detail,
            };
            let raw = inflate(&read(&path)?, MAXIMUM_BYTES).map_err(invalid)?;
            let text = String::from_utf8(raw).map_err(|error| invalid(error.to_string()))?;
            for line in text.lines() {
                let place =
                    parse(line).ok_or_else(|| invalid(format!("linha inválida: {line}")))?;
                landmarks.places.push(place);
            }
            landmarks.attributions.push(metadata.attribution);
        }
        Ok(landmarks)
    }
}

fn parse(line: &str) -> Option<Landmark> {
    let fields: [&str; FIELDS] = line.split('\t').collect::<Vec<_>>().try_into().ok()?;
    let [name, kind, prominence, latitude, longitude, area] = fields;
    Some(Landmark {
        name: name.to_owned(),
        area: area.to_owned(),
        kind: LandmarkKind::from_code(kind)?,
        prominence: prominence.parse().ok()?,
        latitude: latitude.parse().ok()?,
        longitude: longitude.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};

    #[test]
    fn reads_the_places_of_every_region() {
        let folder = Folder::new();
        folder.write(
            "recife/landmarks/metadata.json",
            br#"{"attribution":"a","encoding":"zlib-tsv"}"#,
        );
        folder.write(
            "recife/landmarks/places.bin",
            &deflate("Paço do Frevo\tlandmark\t90\t-8.0614\t-34.8716\tRecife\n".as_bytes()),
        );
        let landmarks = Landmarks::load(&folder.0).unwrap();
        assert_eq!(landmarks.attributions, ["a"]);
        assert_eq!(landmarks.places[0].kind, LandmarkKind::Sight);
        assert_eq!(landmarks.places[0].name, "Paço do Frevo");
    }

    #[test]
    fn refuses_a_broken_line() {
        assert!(parse("Nome\tplaneta\t1\t0\t0\tRecife").is_none());
        assert!(parse("Nome\tshop\t1\t0\t0").is_none());
    }

    #[test]
    #[ignore = "precisa da pasta data com os lugares, indicada em EARTH_LANDMARKS ou EARTH_DATA"]
    fn real_recife_has_its_known_places() {
        let data = std::env::var_os("EARTH_LANDMARKS").map_or_else(real_data, Into::into);
        let places = Landmarks::load(&data.join("regions")).unwrap().places;
        assert!(places.len() > 10_000);
        for (name, kind) in [
            ("Praça do Marco Zero", LandmarkKind::Sight),
            ("Paço do Frevo", LandmarkKind::Sight),
            ("Real Hospital Português", LandmarkKind::Hospital),
            ("Shopping Recife", LandmarkKind::Shopping),
        ] {
            let found = |place: &Landmark| place.name == name && place.kind == kind;
            assert!(places.iter().any(found), "{name}");
        }
    }
}
