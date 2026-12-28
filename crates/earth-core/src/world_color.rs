use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Deserialize;

use crate::data_file::{DataError, parse_metadata, read_optional};
use crate::ground_color::{COLOR_TILE_PIXELS, decoded};
use crate::ground_cover::{GROUND_COVER_TEXELS, GroundCoverImage, linear_byte};
use crate::tile::TileId;

const KEPT_TILES: usize = 24;

#[derive(Clone, Debug, Deserialize)]
pub struct WorldColorMetadata {
    pub attribution: String,
    pub tile_pixels: usize,
    pub max_level: u8,
}

type Picture = Option<Arc<Vec<u8>>>;

pub struct WorldColorStore {
    folder: PathBuf,
    pub metadata: WorldColorMetadata,
    recent: Mutex<VecDeque<(TileId, Picture)>>,
    linear: [f32; 256],
}

impl WorldColorStore {
    pub fn open(folder: &Path) -> Result<Option<Self>, DataError> {
        let path = folder.join("metadata.json");
        let Some(bytes) = read_optional(&path)? else {
            return Ok(None);
        };
        let metadata = parse_metadata(&path, &bytes, |metadata: &WorldColorMetadata| {
            (metadata.tile_pixels != COLOR_TILE_PIXELS)
                .then(|| format!("os blocos deveriam ter {COLOR_TILE_PIXELS} pontos"))
        })?;
        Ok(Some(Self {
            folder: folder.to_path_buf(),
            metadata,
            recent: Mutex::default(),
            linear: std::array::from_fn(|byte| linear_byte(byte as u8)),
        }))
    }

    pub fn under(
        &self,
        tile: TileId,
        cover: Option<GroundCoverImage>,
    ) -> Result<Option<GroundCoverImage>, DataError> {
        let over = cover.as_ref().map(GroundCoverImage::linear_pixels);
        if over
            .as_ref()
            .is_some_and(|pixels| pixels.iter().all(|pixel| pixel[3] >= 1.0))
        {
            return Ok(cover);
        }
        let source = source_of(tile, self.metadata.max_level);
        let Some(picture) = self.picture(source)? else {
            return Ok(cover);
        };
        let mut pixels = self.stretched(&picture, source, tile);
        if let Some(over) = over {
            for (under, over) in pixels.iter_mut().zip(over) {
                let shown = 1.0 - over[3];
                *under = std::array::from_fn(|channel| over[channel] + under[channel] * shown);
            }
        }
        Ok(Some(GroundCoverImage::from_linear(pixels)))
    }

    fn picture(&self, tile: TileId) -> Result<Picture, DataError> {
        let recent = || self.recent.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, picture)) = recent().iter().find(|(known, _)| *known == tile) {
            return Ok(picture.clone());
        }
        let picture = decoded(&self.folder, tile)?.map(Arc::new);
        let mut kept = recent();
        kept.push_front((tile, picture.clone()));
        kept.truncate(KEPT_TILES);
        Ok(picture)
    }

    fn stretched(&self, picture: &[u8], source: TileId, target: TileId) -> Vec<[f32; 4]> {
        let (area, wanted) = (source.bounds(), target.bounds());
        let step = wanted.size / area.size * COLOR_TILE_PIXELS as f64 / GROUND_COVER_TEXELS as f64;
        let left = (wanted.west - area.west) / area.size * COLOR_TILE_PIXELS as f64;
        let top = (area.north - wanted.north) / area.size * COLOR_TILE_PIXELS as f64;
        let last = COLOR_TILE_PIXELS - 1;
        let split = |start: f64, texel: usize| {
            let position = (start + (texel as f64 + 0.5) * step - 0.5).clamp(0.0, last as f64);
            let node = (position as usize).min(last - 1);
            (node, (position - node as f64) as f32)
        };
        (0..GROUND_COVER_TEXELS * GROUND_COVER_TEXELS)
            .map(|index| {
                let (column, u) = split(left, index % GROUND_COVER_TEXELS);
                let (row, v) = split(top, index / GROUND_COVER_TEXELS);
                let at = |right: usize, down: usize, channel: usize| {
                    let pixel = (row + down) * COLOR_TILE_PIXELS + column + right;
                    self.linear[usize::from(picture[pixel * 3 + channel])]
                };
                let mix = |channel: usize| {
                    (at(0, 0, channel) * (1.0 - u) + at(1, 0, channel) * u) * (1.0 - v)
                        + (at(0, 1, channel) * (1.0 - u) + at(1, 1, channel) * u) * v
                };
                [mix(0), mix(1), mix(2), 1.0]
            })
            .collect()
    }
}

fn source_of(tile: TileId, max_level: u8) -> TileId {
    let wanted = tile.level.saturating_sub(1).min(max_level);
    let shift = tile.level - wanted;
    TileId::new(wanted, tile.x >> shift, tile.y >> shift)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, real_data};

    #[test]
    fn a_missing_folder_means_no_picture_of_the_world() {
        assert!(WorldColorStore::open(&Folder::new().0).unwrap().is_none());
    }

    #[test]
    fn each_tile_uses_the_picture_with_the_same_sharpness() {
        assert_eq!(source_of(TileId::new(0, 1, 0), 8), TileId::new(0, 1, 0));
        assert_eq!(source_of(TileId::new(6, 9, 5), 8), TileId::new(5, 4, 2));
        assert_eq!(source_of(TileId::new(12, 33, 18), 8), TileId::new(8, 2, 1));
    }

    #[test]
    fn stretching_is_smooth_and_covers_everything() {
        let folder = Folder::new();
        folder.write(
            "metadata.json",
            br#"{"attribution":"a","tile_pixels":512,"max_level":8}"#,
        );
        let store = WorldColorStore::open(&folder.0).unwrap().unwrap();
        let picture: Vec<u8> = (0..COLOR_TILE_PIXELS * COLOR_TILE_PIXELS)
            .flat_map(|index| [(index % COLOR_TILE_PIXELS / 2) as u8; 3])
            .collect();
        let source = TileId::new(8, 0, 0);
        let pixels = store.stretched(&picture, source, TileId::new(11, 3, 0));
        let row = &pixels[..GROUND_COVER_TEXELS];
        assert!(row.is_sorted_by(|a, b| a[0] <= b[0] + 1e-5));
        let largest_step = row.windows(2).map(|pair| pair[1][0] - pair[0][0]);
        assert!(largest_step.fold(0.0, f32::max) < 0.01);
        assert!(pixels.iter().all(|pixel| pixel[3] == 1.0));
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn the_real_desert_is_brighter_than_the_real_forest() {
        let Some(store) = WorldColorStore::open(&real_data().join("ground_color")).unwrap() else {
            return;
        };
        let red = |latitude, longitude| {
            let tile = TileId::containing(9, latitude, longitude);
            let image = store.under(tile, None).unwrap().unwrap();
            image.linear_pixels().iter().map(|p| p[0]).sum::<f32>()
        };
        assert!(red(23.0, 12.0) > 3.0 * red(-3.5, -64.0));
    }
}
