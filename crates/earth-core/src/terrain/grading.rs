use std::io::Read;
use std::path::{Path, PathBuf};

use flate2::read::ZlibDecoder;

use super::{Heightfield, TerrainError};
use crate::tile::{TILE_SAMPLES, TileId};

const RECORD_BYTES: usize = 6;
const METRES_PER_UNIT: f32 = 0.01;

#[derive(Default)]
pub(super) struct Grading {
    folders: Vec<PathBuf>,
}

impl Grading {
    pub fn open(streets_root: &Path) -> Self {
        let mut folders: Vec<PathBuf> = std::fs::read_dir(streets_root)
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path().join("streets").join("grading")))
            .filter(|folder| folder.join("metadata.json").is_file())
            .collect();
        folders.sort();
        Self { folders }
    }

    pub fn apply(&self, tile: TileId, heights: &mut Heightfield) -> Result<(), TerrainError> {
        for folder in &self.folders {
            let path = folder
                .join(tile.level.to_string())
                .join(tile.x.to_string())
                .join(format!("{}.bin", tile.y));
            let Ok(compressed) = std::fs::read(&path) else {
                continue;
            };
            let mut records = Vec::new();
            ZlibDecoder::new(compressed.as_slice())
                .take((TILE_SAMPLES * TILE_SAMPLES * RECORD_BYTES) as u64)
                .read_to_end(&mut records)
                .map_err(|error| TerrainError::InvalidTile {
                    path: path.clone(),
                    detail: error.to_string(),
                })?;
            *heights = graded(heights, &records);
        }
        Ok(())
    }
}

fn graded(heights: &Heightfield, records: &[u8]) -> Heightfield {
    let mut samples: Vec<f32> = (0..TILE_SAMPLES * TILE_SAMPLES)
        .map(|index| heights.at(index % TILE_SAMPLES, index / TILE_SAMPLES))
        .collect();
    for record in records.as_chunks::<RECORD_BYTES>().0 {
        let [a, b, c, d, low, high] = *record;
        if let Some(sample) = samples.get_mut(u32::from_le_bytes([a, b, c, d]) as usize) {
            *sample += f32::from(i16::from_le_bytes([low, high])) * METRES_PER_UNIT;
        }
    }
    Heightfield::from_fn(|column, row| samples[row * TILE_SAMPLES + column])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_only_the_listed_samples_by_the_listed_centimetres() {
        let flat = Heightfield::from_fn(|_, _| 10.0);
        let index = (3 * TILE_SAMPLES + 2) as u32;
        let mut records = index.to_le_bytes().to_vec();
        records.extend((-150_i16).to_le_bytes());
        let changed = graded(&flat, &records);
        assert!((changed.at(2, 3) - 8.5).abs() < 0.001);
        assert!((changed.at(3, 3) - 10.0).abs() < 0.001);
    }
}
