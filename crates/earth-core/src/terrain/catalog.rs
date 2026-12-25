use serde::Deserialize;

use super::TerrainError;
use crate::tile::{TILE_SAMPLES, TileId};

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct TerrainMetadata {
    pub source: String,
    pub attribution: String,
    pub min_level: u8,
    pub max_level: u8,
    pub tile_samples: usize,
    pub encoding: String,
    #[serde(default)]
    pub bounds: Option<[f64; 4]>,
    #[serde(default)]
    pub known_issues: Vec<KnownIssue>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct KnownIssue {
    pub place: String,
    pub latitude: f64,
    pub longitude: f64,
    pub published_height_m: f64,
    pub obtained_height_m: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainCatalog {
    pub layers: Vec<TerrainMetadata>,
}

impl TerrainMetadata {
    fn contains(&self, latitude: f64, longitude: f64) -> bool {
        self.bounds.is_none_or(|[west, south, east, north]| {
            (west..=east).contains(&longitude) && (south..=north).contains(&latitude)
        })
    }

    pub(super) fn touches(&self, tile: TileId) -> bool {
        let area = tile.bounds();
        self.bounds.is_none_or(|[west, south, east, north]| {
            west < area.east() && area.west < east && south < area.north && area.south() < north
        })
    }

    pub(super) fn has_level(&self, level: u8) -> bool {
        (self.min_level..=self.max_level).contains(&level)
    }
}

impl TerrainCatalog {
    pub fn can_refine(&self, tile: TileId) -> bool {
        self.layers
            .iter()
            .any(|layer| tile.level < layer.max_level && layer.touches(tile))
    }

    pub fn finest_level(&self, latitude: f64, longitude: f64) -> Option<u8> {
        self.layers_at(latitude, longitude)
            .map(|layer| layer.max_level)
            .max()
    }

    pub fn layers_at(
        &self,
        latitude: f64,
        longitude: f64,
    ) -> impl Iterator<Item = &TerrainMetadata> {
        self.layers
            .iter()
            .filter(move |layer| layer.contains(latitude, longitude))
    }
}

pub(super) fn parse_metadata(bytes: &[u8]) -> Result<TerrainMetadata, TerrainError> {
    let metadata: TerrainMetadata = serde_json::from_slice(bytes)
        .map_err(|error| TerrainError::InvalidMetadata(error.to_string()))?;
    let problem = if metadata.tile_samples != TILE_SAMPLES {
        Some(format!("tile_samples deveria ser {TILE_SAMPLES}"))
    } else if metadata.encoding != "zlib-i16le" {
        Some(format!("codificação desconhecida: {}", metadata.encoding))
    } else if metadata.min_level > metadata.max_level || metadata.max_level > 20 {
        Some("intervalo de níveis inválido".to_owned())
    } else {
        None
    };
    match problem {
        Some(detail) => Err(TerrainError::InvalidMetadata(detail)),
        None => Ok(metadata),
    }
}
