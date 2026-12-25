use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::data_file::{DataError, inflate_exact, open_layers, read_optional, region_folders};
use crate::tile::{TILE_CELLS, TILE_SAMPLES, TileId};

const SAMPLE_COUNT: usize = TILE_SAMPLES * TILE_SAMPLES;
pub const GROUND_COVER_TEXELS: usize = TILE_CELLS;

#[derive(Clone, Debug, Deserialize)]
pub struct GroundCoverMetadata {
    pub attribution: String,
    pub min_level: u8,
    pub max_level: u8,
    pub tile_samples: usize,
    pub encoding: String,
    pub color_linear: [f32; 3],
    pub bounds: [f64; 4],
}

impl GroundCoverMetadata {
    fn problem(&self) -> Option<String> {
        if self.tile_samples != TILE_SAMPLES {
            Some(format!("tile_samples deveria ser {TILE_SAMPLES}"))
        } else if self.encoding != "zlib-u8" {
            Some(format!("codificação desconhecida: {}", self.encoding))
        } else if self.min_level > self.max_level || self.max_level > 20 {
            Some("intervalo de níveis inválido".to_owned())
        } else if self
            .color_linear
            .iter()
            .any(|value| !(0.0..=1.0).contains(value))
        {
            Some("cor fora do intervalo de 0 a 1".to_owned())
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

#[derive(Debug, PartialEq)]
pub struct GroundCoverImage {
    pub size: usize,
    pub mips: Vec<u8>,
    pub mip_count: u32,
}

impl GroundCoverImage {
    fn new(coverage: Vec<f32>, color_linear: [f32; 3]) -> Self {
        Self::from_linear(
            coverage
                .into_iter()
                .map(|share| {
                    let [red, green, blue] = color_linear.map(|value| value * share);
                    [red, green, blue, share]
                })
                .collect(),
        )
    }

    pub(crate) fn from_linear(premultiplied: Vec<[f32; 4]>) -> Self {
        let mut mips = Vec::new();
        let mut mip_count = 0;
        let mut level = premultiplied;
        let mut size = GROUND_COVER_TEXELS;
        loop {
            mips.extend(level.iter().flat_map(|[red, green, blue, share]| {
                let [red, green, blue] = [red, green, blue].map(|value| srgb_byte(*value));
                [red, green, blue, (share * 255.0).round() as u8]
            }));
            mip_count += 1;
            if size == 1 {
                break;
            }
            let half = size / 2;
            level = (0..half * half)
                .map(|index| {
                    let corner = index / half * 2 * size + index % half * 2;
                    let sources = [corner, corner + 1, corner + size, corner + size + 1];
                    std::array::from_fn(|channel| {
                        sources
                            .iter()
                            .map(|source| level[*source][channel])
                            .sum::<f32>()
                            / 4.0
                    })
                })
                .collect();
            size = half;
        }
        Self {
            size: GROUND_COVER_TEXELS,
            mips,
            mip_count,
        }
    }

    pub(crate) fn linear_pixels(&self) -> Vec<[f32; 4]> {
        self.mips[..self.size * self.size * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|texel| {
                let [red, green, blue] = [texel[0], texel[1], texel[2]].map(linear_byte);
                [red, green, blue, f32::from(texel[3]) / 255.0]
            })
            .collect()
    }
}

pub(crate) fn linear_byte(byte: u8) -> f32 {
    let value = f32::from(byte) / 255.0;
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb_byte(linear: f32) -> u8 {
    let encoded = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round() as u8
}

#[derive(Default)]
pub struct GroundCoverStore {
    layers: Vec<(PathBuf, GroundCoverMetadata)>,
}

impl GroundCoverStore {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        Ok(Self {
            layers: open_layers(
                region_folders(regions, "ground_cover")?,
                GroundCoverMetadata::problem,
            )?,
        })
    }

    pub fn credits(&self, latitude: f64, longitude: f64) -> impl Iterator<Item = &str> {
        self.layers
            .iter()
            .filter(move |(_, metadata)| metadata.contains(latitude, longitude))
            .map(|(_, metadata)| metadata.attribution.as_str())
    }

    pub fn paint(&self, tile: TileId) -> Result<Option<GroundCoverImage>, DataError> {
        for (folder, metadata) in &self.layers {
            if tile.level < metadata.min_level || !metadata.touches(tile) {
                continue;
            }
            let mut source = tile;
            while source.level > metadata.max_level
                && let Some(parent) = source.parent()
            {
                source = parent;
            }
            let path = folder.join(format!("{}/{}/{}.bin", source.level, source.x, source.y));
            let Some(compressed) = read_optional(&path)? else {
                continue;
            };
            let nodes = inflate_exact(&compressed, SAMPLE_COUNT)
                .map_err(|detail| DataError::InvalidContent { path, detail })?;
            let coverage = resample(&nodes, source, tile);
            if coverage.iter().any(|share| *share > 0.0) {
                return Ok(Some(GroundCoverImage::new(coverage, metadata.color_linear)));
            }
        }
        Ok(None)
    }
}

fn resample(nodes: &[u8], source: TileId, target: TileId) -> Vec<f32> {
    let (source, target) = (source.bounds(), target.bounds());
    let ratio = target.size / source.size;
    let left = (target.west - source.west) / source.size * TILE_CELLS as f64;
    let top = (source.north - target.north) / source.size * TILE_CELLS as f64;
    let split = |start: f64, texel: usize| {
        let position = start + (texel as f64 + 0.5) * ratio;
        let node = (position as usize).min(TILE_CELLS - 1);
        (node, (position - node as f64) as f32)
    };
    (0..GROUND_COVER_TEXELS * GROUND_COVER_TEXELS)
        .map(|index| {
            let (column, u) = split(left, index % GROUND_COVER_TEXELS);
            let (row, v) = split(top, index / GROUND_COVER_TEXELS);
            let at = |right: usize, down: usize| {
                f32::from(nodes[(row + down) * TILE_SAMPLES + column + right]) / 255.0
            };
            (at(0, 0) * (1.0 - u) + at(1, 0) * u) * (1.0 - v)
                + (at(0, 1) * (1.0 - u) + at(1, 1) * u) * v
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};

    fn alpha(image: &GroundCoverImage, column: usize, row: usize) -> u8 {
        image.mips[(row * image.size + column) * 4 + 3]
    }

    #[test]
    fn paints_the_covered_side_and_magnifies_deeper_tiles() {
        let folder = Folder::new();
        let tile = TileId::containing(12, -8.12, -34.9);
        folder.write(
            "recife/ground_cover/metadata.json",
            br#"{"attribution":"a","min_level":12,"max_level":12,"tile_samples":257,"encoding":"zlib-u8","color_linear":[0.5,0.25,0.1],"bounds":[-35.4,-8.6,-34.7,-7.5]}"#,
        );
        let nodes: Vec<u8> = (0..SAMPLE_COUNT)
            .map(|index| if index % TILE_SAMPLES < 128 { 255 } else { 0 })
            .collect();
        folder.write(
            &format!("recife/ground_cover/12/{}/{}.bin", tile.x, tile.y),
            &deflate(&nodes),
        );
        let store = GroundCoverStore::open(&folder.0).unwrap();
        let image = store.paint(tile).unwrap().unwrap();
        assert_eq!((alpha(&image, 10, 10), alpha(&image, 200, 10)), (255, 0));
        assert_eq!(image.mips[..3], [188, 137, 89]);
        assert_eq!(image.mip_count, 9);
        assert_eq!(image.mips.len(), 87_381 * 4);
        let [west, east, ..] = tile.children();
        assert_eq!(alpha(&store.paint(west).unwrap().unwrap(), 200, 10), 255);
        assert!(store.paint(east).unwrap().is_none());
        assert!(store.paint(tile.parent().unwrap()).unwrap().is_none());
        assert_eq!(store.credits(-8.12, -34.9).count(), 1);
        assert_eq!(store.credits(0.0, 0.0).count(), 0);
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_sand_covers_boa_viagem_and_not_the_airport() {
        let store = GroundCoverStore::open(&real_data().join("regions")).unwrap();
        let share = |latitude, longitude| {
            let tile = TileId::containing(12, latitude, longitude);
            let (column, row) = tile.bounds().fractions(latitude, longitude);
            let texel = |fraction: f64| (fraction * GROUND_COVER_TEXELS as f64) as usize;
            store.paint(tile).unwrap().map_or(0, |image| {
                (-3..=3)
                    .flat_map(|down: isize| (-3..=3).map(move |right: isize| (right, down)))
                    .map(|(right, down)| {
                        alpha(
                            &image,
                            texel(column).saturating_add_signed(right),
                            texel(row).saturating_add_signed(down),
                        )
                    })
                    .max()
                    .unwrap_or(0)
            })
        };
        assert!(share(-8.1185, -34.8939) > 128);
        assert_eq!(share(-8.1264, -34.9230), 0);
    }
}
