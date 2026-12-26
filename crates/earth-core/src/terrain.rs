mod catalog;
mod grading;
mod heightfield;
mod store;
mod water_margin;

use std::fmt;
use std::path::PathBuf;

use crate::tile::TILE_SAMPLES;
pub use catalog::{KnownIssue, TerrainCatalog, TerrainMetadata};
pub use heightfield::Heightfield;
pub use store::{LoadedHeights, TerrainStore};

const SAMPLE_COUNT: usize = TILE_SAMPLES * TILE_SAMPLES;

pub const LOWEST_ELEVATION_M: f64 = -11_000.0;
pub const HIGHEST_ELEVATION_M: f64 = 9_000.0;

#[derive(Debug)]
pub enum TerrainError {
    Read { path: PathBuf, detail: String },
    InvalidMetadata(String),
    InvalidTile { path: PathBuf, detail: String },
}

impl fmt::Display for TerrainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, detail } => {
                write!(f, "Não foi possível ler {}: {detail}", path.display())
            }
            Self::InvalidMetadata(detail) => {
                write!(f, "metadata.json do relevo é inválido: {detail}")
            }
            Self::InvalidTile { path, detail } => {
                write!(
                    f,
                    "Bloco de relevo inválido em {}: {detail}",
                    path.display()
                )
            }
        }
    }
}

impl std::error::Error for TerrainError {}

#[cfg(test)]
pub(crate) mod tests;
