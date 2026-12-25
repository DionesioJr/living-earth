use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Deserialize;

use super::{CONSTITUENT_COUNT, CONSTITUENTS, TidalForcing, TidalPlace};
use crate::data_file::{DataError, inflate_exact, parse_metadata, read_optional};
use crate::geodesy::wrap_longitude;
use crate::tide::{EquilibriumTide, TideModel};
use crate::time::Instant;

const CACHED_TILES: usize = 8;

#[derive(Clone, Debug, Deserialize)]
pub struct TideMetadata {
    pub source: String,
    pub attribution: String,
    pub license: String,
    pub data_timestamp: String,
    pub constituents: Vec<String>,
    pub scale_m: f64,
    pub cells_per_degree: usize,
    pub tile_cells: usize,
    pub encoding: String,
    pub absent_distance: u8,
}

impl TideMetadata {
    fn problem(&self) -> Option<String> {
        if self.constituents != CONSTITUENTS {
            Some("constantes de maré diferentes das esperadas".to_owned())
        } else if self.encoding != "zlib(u8 distance_km, delta-i16le components)" {
            Some(format!("codificação desconhecida: {}", self.encoding))
        } else if self.scale_m <= 0.0 {
            Some("escala inválida".to_owned())
        } else if self.tile_cells == 0
            || self.tile_cells > 1024
            || self.cells_per_degree == 0
            || self.cells_per_degree > 64
            || !(180 * self.cells_per_degree).is_multiple_of(self.tile_cells)
        {
            Some("dimensões da grade inválidas".to_owned())
        } else {
            None
        }
    }

    fn samples(&self) -> usize {
        self.tile_cells + 1
    }
}

#[derive(Clone, Debug, PartialEq)]
struct TideTile {
    distance: Vec<u8>,
    components: Vec<i16>,
}

impl TideTile {
    fn decode(compressed: &[u8], metadata: &TideMetadata) -> Result<Self, String> {
        let count = metadata.samples() * metadata.samples();
        let mut distance = inflate_exact(compressed, count * (1 + 4 * CONSTITUENT_COUNT))?;
        let differences = distance.split_off(count);
        let mut components = Vec::with_capacity(count * 2 * CONSTITUENT_COUNT);
        for plane in differences.chunks_exact(count * 2) {
            let mut value = 0_i16;
            components.extend(plane.as_chunks().0.iter().map(|pair| {
                value = value.wrapping_add(i16::from_le_bytes(*pair));
                value
            }));
        }
        Ok(Self {
            distance,
            components,
        })
    }
}

type CachedTile = ((usize, usize), Option<Arc<TideTile>>);

pub struct TideAtlas {
    folder: PathBuf,
    metadata: TideMetadata,
    cache: Mutex<VecDeque<CachedTile>>,
}

impl TideAtlas {
    pub fn open(folder: &Path) -> Result<Option<Self>, DataError> {
        let path = folder.join("metadata.json");
        let Some(bytes) = read_optional(&path)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            folder: folder.to_path_buf(),
            metadata: parse_metadata(&path, &bytes, TideMetadata::problem)?,
            cache: Mutex::default(),
        }))
    }

    pub fn metadata(&self) -> &TideMetadata {
        &self.metadata
    }

    pub fn place(&self, latitude_deg: f64, longitude_deg: f64) -> Option<TidalPlace> {
        let cells = self.metadata.tile_cells;
        let per_degree = self.metadata.cells_per_degree as f64;
        let row = (90.0 - latitude_deg.clamp(-90.0, 90.0)) * per_degree;
        let column = (wrap_longitude(longitude_deg) + 180.0) * per_degree;
        let last = |degrees: usize| degrees * self.metadata.cells_per_degree - 1;
        let top = (row as usize).min(last(180));
        let left = (column as usize).min(last(360));
        let tile = self.tile(left / cells, top / cells)?;
        self.interpolate(
            &tile,
            (left % cells, top % cells),
            (column - left as f64, row - top as f64),
        )
    }

    fn interpolate(
        &self,
        tile: &TideTile,
        (left, top): (usize, usize),
        (x, y): (f64, f64),
    ) -> Option<TidalPlace> {
        let samples = self.metadata.samples();
        let first = top * samples + left;
        let corners = [
            (first, (1.0 - x) * (1.0 - y)),
            (first + 1, x * (1.0 - y)),
            (first + samples, (1.0 - x) * y),
            (first + samples + 1, x * y),
        ]
        .map(|(cell, weight)| {
            let known = tile.distance[cell] != self.metadata.absent_distance;
            (cell, if known { weight } else { 0.0 })
        });
        let total: f64 = corners.iter().map(|(_, weight)| weight).sum();
        if total <= 0.0 {
            return None;
        }
        let blend = |value: &dyn Fn(usize) -> f64| {
            corners
                .iter()
                .filter(|(_, weight)| *weight > 0.0)
                .map(|(cell, weight)| weight * value(*cell))
                .sum::<f64>()
                / total
        };
        let plane = |index: usize| {
            let start = index * samples * samples;
            blend(&|cell| f64::from(tile.components[start + cell])) * self.metadata.scale_m
        };
        Some(TidalPlace {
            model_distance_km: blend(&|cell| f64::from(tile.distance[cell])),
            in_phase_m: std::array::from_fn(|index| plane(2 * index)),
            quadrature_m: std::array::from_fn(|index| plane(2 * index + 1)),
        })
    }

    fn tile(&self, column: usize, row: usize) -> Option<Arc<TideTile>> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, tile)) = cache.iter().find(|(key, _)| *key == (column, row)) {
            return tile.clone();
        }
        let tile = self.load(column, row).unwrap_or_else(|error| {
            eprintln!("{error}");
            None
        });
        if cache.len() == CACHED_TILES {
            cache.pop_front();
        }
        cache.push_back(((column, row), tile.clone()));
        tile
    }

    fn load(&self, column: usize, row: usize) -> Result<Option<Arc<TideTile>>, DataError> {
        let path = self.folder.join(format!("{column}/{row}.bin"));
        let Some(compressed) = read_optional(&path)? else {
            return Ok(None);
        };
        match TideTile::decode(&compressed, &self.metadata) {
            Ok(tile) => Ok(Some(Arc::new(tile))),
            Err(detail) => Err(DataError::InvalidContent { path, detail }),
        }
    }
}

impl TideModel for TideAtlas {
    fn height_m(&self, latitude_deg: f64, longitude_deg: f64, instant: Instant) -> f64 {
        self.place(latitude_deg, longitude_deg).map_or_else(
            || EquilibriumTide.height_m(latitude_deg, longitude_deg, instant),
            |place| place.height_m(&TidalForcing::at(instant)),
        )
    }
}
