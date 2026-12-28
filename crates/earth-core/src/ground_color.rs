use std::path::{Path, PathBuf};

use serde::Deserialize;
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;

use crate::data_file::{DataError, inflate_exact, open_layers, read_optional, region_folders};
use crate::ground_cover::{GROUND_COVER_TEXELS, GroundCoverImage, linear_byte};
use crate::tile::TileId;

pub const COLOR_TILE_PIXELS: usize = 512;
pub const CLASS_TILE_PIXELS: usize = 256;
pub const COLOR_TILE_MIPS: u32 = 6;
const LOWEST_PAINTED_LEVEL: u8 = 10;
const CLASS_WEIGHTS: usize = 4;

#[derive(Clone, Debug, Deserialize)]
pub struct GroundColorMetadata {
    pub attribution: String,
    pub tile_pixels: usize,
    pub class_pixels: usize,
    pub fine_level: u8,
    pub far_level: u8,
    pub bounds: [f64; 4],
}

impl GroundColorMetadata {
    fn problem(&self) -> Option<String> {
        if self.tile_pixels != COLOR_TILE_PIXELS || self.class_pixels != CLASS_TILE_PIXELS {
            Some(format!(
                "os blocos deveriam ter {COLOR_TILE_PIXELS} e {CLASS_TILE_PIXELS} pontos"
            ))
        } else if self.far_level < LOWEST_PAINTED_LEVEL || self.fine_level != self.far_level + 2 {
            Some("níveis inválidos".to_owned())
        } else {
            None
        }
    }

    fn contains(&self, latitude: f64, longitude: f64) -> bool {
        let [west, south, east, north] = self.bounds;
        (west..=east).contains(&longitude) && (south..=north).contains(&latitude)
    }

    fn touches(&self, tile: TileId) -> bool {
        let [west, south, east, north] = self.bounds;
        let area = tile.bounds();
        west < area.east() && area.west < east && south < area.north && area.south() < north
    }
}

pub struct ColorTile {
    pub mips: Vec<Vec<u8>>,
    pub class_weights: Option<Vec<u8>>,
}

#[derive(Default)]
pub struct GroundColorStore {
    layers: Vec<(PathBuf, GroundColorMetadata)>,
}

impl GroundColorStore {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        Ok(Self {
            layers: open_layers(
                region_folders(regions, "ground_color")?,
                GroundColorMetadata::problem,
            )?,
        })
    }

    pub fn credits(&self, latitude: f64, longitude: f64) -> impl Iterator<Item = &str> {
        self.layers
            .iter()
            .filter(move |(_, metadata)| metadata.contains(latitude, longitude))
            .map(|(_, metadata)| metadata.attribution.as_str())
    }

    pub fn detail_textures(&self) -> Option<PathBuf> {
        self.layers
            .iter()
            .map(|(folder, _)| folder.join("detail.png"))
            .find(|path| path.is_file())
    }

    pub fn finest_level(&self) -> Option<u8> {
        self.layers.first().map(|(_, metadata)| metadata.fine_level)
    }

    pub fn tile(&self, tile: TileId) -> Result<Option<ColorTile>, DataError> {
        for (folder, metadata) in &self.layers {
            if !metadata.touches(tile) {
                continue;
            }
            let Some(pixels) = decoded(folder, tile)? else {
                continue;
            };
            let mut mips = vec![with_alpha(&pixels)];
            let mut size = COLOR_TILE_PIXELS;
            for _ in 1..COLOR_TILE_MIPS {
                let next = halved_rgba(&mips[mips.len() - 1], size);
                size /= 2;
                mips.push(next);
            }
            let path = folder.join(format!("{}/{}/{}.class", tile.level, tile.x, tile.y));
            let class_weights = match read_optional(&path)? {
                Some(compressed) => {
                    let classes = inflate_exact(&compressed, CLASS_TILE_PIXELS * CLASS_TILE_PIXELS)
                        .map_err(|detail| DataError::InvalidContent { path, detail })?;
                    Some(weights_of(&classes))
                }
                None => None,
            };
            return Ok(Some(ColorTile {
                mips,
                class_weights,
            }));
        }
        Ok(None)
    }

    pub fn paint(
        &self,
        tile: TileId,
        sand: Option<GroundCoverImage>,
    ) -> Result<Option<GroundCoverImage>, DataError> {
        for (folder, metadata) in &self.layers {
            if tile.level < LOWEST_PAINTED_LEVEL || !metadata.touches(tile) {
                continue;
            }
            let pixels = composed(folder, metadata.far_level, tile)?;
            if pixels.iter().all(|pixel| pixel[3] == 0.0) {
                continue;
            }
            let under = sand.as_ref().map(GroundCoverImage::linear_pixels);
            let merged = pixels
                .into_iter()
                .enumerate()
                .map(|(index, pixel)| match &under {
                    Some(under) if pixel[3] == 0.0 => under[index],
                    _ => pixel,
                })
                .collect();
            return Ok(Some(GroundCoverImage::from_linear(merged)));
        }
        Ok(sand)
    }
}

fn composed(folder: &Path, level: u8, tile: TileId) -> Result<Vec<[f32; 4]>, DataError> {
    let size = GROUND_COVER_TEXELS;
    let mut pixels = vec![[0.0; 4]; size * size];
    let target = tile.bounds();
    let coarser = tile.level.max(level) - level;
    let finer = level.saturating_sub(tile.level);
    let first = TileId::new(
        level,
        (tile.x << finer) >> coarser,
        (tile.y << finer) >> coarser,
    );
    let side = 1_u32 << finer;
    for down in 0..side {
        for across in 0..side {
            let source = TileId::new(level, first.x + across, first.y + down);
            let Some(image) = decoded(folder, source)? else {
                continue;
            };
            let area = source.bounds();
            let span = size / side as usize;
            let ratio = target.size / area.size;
            let origin_x = (target.west - area.west) / area.size;
            let origin_y = (area.north - target.north) / area.size;
            let step = COLOR_TILE_PIXELS as f64 / size as f64 * ratio;
            let samples = (step.ceil() as usize).clamp(1, 4);
            for row in 0..span {
                for column in 0..span {
                    let mut sum = [0.0_f32; 3];
                    for sub_row in 0..samples {
                        for sub_column in 0..samples {
                            let at = |start: f64, texel: usize, sub: usize| {
                                let inside = texel as f64 + (sub as f64 + 0.5) / samples as f64;
                                let base = if finer > 0 { 0.0 } else { start };
                                let fraction = base + inside * step / COLOR_TILE_PIXELS as f64;
                                ((fraction * COLOR_TILE_PIXELS as f64) as usize)
                                    .min(COLOR_TILE_PIXELS - 1)
                            };
                            let x = at(origin_x, column, sub_column);
                            let y = at(origin_y, row, sub_row);
                            let start = (y * COLOR_TILE_PIXELS + x) * 3;
                            for (total, byte) in sum.iter_mut().zip(&image[start..start + 3]) {
                                *total += linear_byte(*byte);
                            }
                        }
                    }
                    let [red, green, blue] = sum.map(|value| value / (samples * samples) as f32);
                    let index =
                        (down as usize * span + row) * size + across as usize * span + column;
                    pixels[index] = [red, green, blue, 1.0];
                }
            }
        }
    }
    Ok(pixels)
}

pub(crate) fn decoded(folder: &Path, tile: TileId) -> Result<Option<Vec<u8>>, DataError> {
    let path = folder.join(format!("{}/{}/{}.jpg", tile.level, tile.x, tile.y));
    let Some(bytes) = read_optional(&path)? else {
        return Ok(None);
    };
    let pixels = JpegDecoder::new(ZCursor::new(&bytes))
        .decode()
        .map_err(|error| DataError::InvalidContent {
            path: path.clone(),
            detail: error.to_string(),
        })?;
    if pixels.len() != COLOR_TILE_PIXELS * COLOR_TILE_PIXELS * 3 {
        return Err(DataError::InvalidContent {
            path,
            detail: format!("a imagem não tem {COLOR_TILE_PIXELS} pontos de lado"),
        });
    }
    Ok(Some(pixels))
}

fn with_alpha(pixels: &[u8]) -> Vec<u8> {
    pixels
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
        .collect()
}

fn halved_rgba(pixels: &[u8], size: usize) -> Vec<u8> {
    let half = size / 2;
    let mut result = Vec::with_capacity(half * half * 4);
    for row in 0..half {
        for column in 0..half {
            let corner = (row * 2 * size + column * 2) * 4;
            for channel in 0..4 {
                let total: u32 = [0, 4, size * 4, size * 4 + 4]
                    .iter()
                    .map(|step| u32::from(pixels[corner + step + channel]))
                    .sum();
                result.push(((total + 2) / 4) as u8);
            }
        }
    }
    result
}

fn weights_of(classes: &[u8]) -> Vec<u8> {
    classes
        .iter()
        .flat_map(|class| {
            let mut weights = [0_u8; CLASS_WEIGHTS];
            if let Some(weight) = weights.get_mut(usize::from(*class)) {
                *weight = 255;
            }
            weights
        })
        .collect()
}

#[cfg(test)]
mod tests;
