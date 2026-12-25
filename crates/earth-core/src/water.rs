use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::data_file::{DataError, inflate_exact, open_layers, read_optional, region_folders};
use crate::tile::{TILE_CELLS, TILE_SAMPLES, TileId};

const SAMPLE_COUNT: usize = TILE_SAMPLES * TILE_SAMPLES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WaterClass {
    Land = 0,
    Ocean = 1,
    Lake = 2,
    River = 3,
    Unknown = 255,
}

impl WaterClass {
    fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Land),
            1 => Some(Self::Ocean),
            2 => Some(Self::Lake),
            3 => Some(Self::River),
            255 => Some(Self::Unknown),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct WaterMetadata {
    pub source: String,
    pub attribution: String,
    pub min_level: u8,
    pub max_level: u8,
    pub tile_samples: usize,
    pub encoding: String,
}

impl WaterMetadata {
    fn problem(&self) -> Option<String> {
        if self.tile_samples != TILE_SAMPLES {
            Some(format!("tile_samples deveria ser {TILE_SAMPLES}"))
        } else if self.encoding != "zlib-u8" {
            Some(format!("codificação desconhecida: {}", self.encoding))
        } else if self.min_level > self.max_level || self.max_level > 20 {
            Some("intervalo de níveis inválido".to_owned())
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WaterMask {
    classes: Vec<WaterClass>,
}

impl WaterMask {
    pub fn decode(compressed: &[u8]) -> Result<Self, String> {
        let classes = inflate_exact(compressed, SAMPLE_COUNT)?
            .into_iter()
            .map(|code| {
                WaterClass::from_code(code)
                    .ok_or_else(|| format!("classe de água desconhecida: {code}"))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { classes })
    }

    pub fn classes(&self) -> &[WaterClass] {
        &self.classes
    }

    pub fn at(&self, column: usize, row: usize) -> WaterClass {
        self.classes[row * TILE_SAMPLES + column]
    }

    pub fn nearest(&self, column_fraction: f64, row_fraction: f64) -> WaterClass {
        let index = |fraction: f64| (fraction.clamp(0.0, 1.0) * TILE_CELLS as f64).round() as usize;
        self.at(index(column_fraction), index(row_fraction))
    }

    fn resampled(&self, own: TileId, target: TileId) -> Self {
        let (own, target) = (own.bounds(), target.bounds());
        let ratio = target.size / own.size;
        let left = (target.west - own.west) / own.size;
        let top = (own.north - target.north) / own.size;
        let fraction = |start: f64, index: usize| start + ratio * index as f64 / TILE_CELLS as f64;
        Self {
            classes: (0..SAMPLE_COUNT)
                .map(|index| {
                    self.nearest(
                        fraction(left, index % TILE_SAMPLES),
                        fraction(top, index / TILE_SAMPLES),
                    )
                })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoadedWater {
    pub mask: WaterMask,
    pub source_level: u8,
}

pub struct WaterStore {
    layers: Vec<(PathBuf, WaterMetadata)>,
}

impl WaterStore {
    pub fn open(global: &Path, regions: &Path) -> Result<Self, DataError> {
        let mut folders = vec![global.to_path_buf()];
        folders.extend(region_folders(regions, "water")?);
        Ok(Self {
            layers: open_layers(folders, WaterMetadata::problem)?,
        })
    }

    pub fn metadata(&self) -> impl Iterator<Item = &WaterMetadata> {
        self.layers.iter().map(|(_, metadata)| metadata)
    }

    pub fn load(&self, tile: TileId) -> Result<Option<LoadedWater>, DataError> {
        Ok(self
            .read_with_fallback(tile)?
            .map(|(id, mask)| LoadedWater {
                mask: if id == tile {
                    mask
                } else {
                    mask.resampled(id, tile)
                },
                source_level: id.level,
            }))
    }

    pub fn class_at(&self, latitude: f64, longitude: f64) -> Result<Option<WaterClass>, DataError> {
        let Some(finest) = self.metadata().map(|layer| layer.max_level).max() else {
            return Ok(None);
        };
        let tile = TileId::containing(finest, latitude, longitude);
        Ok(self.read_with_fallback(tile)?.map(|(id, mask)| {
            let (column, row) = id.bounds().fractions(latitude, longitude);
            mask.nearest(column, row)
        }))
    }

    fn read_with_fallback(&self, tile: TileId) -> Result<Option<(TileId, WaterMask)>, DataError> {
        let mut candidate = Some(tile);
        while let Some(id) = candidate {
            if let Some(mask) = self.read(id)? {
                return Ok(Some((id, mask)));
            }
            candidate = id.parent();
        }
        Ok(None)
    }

    fn read(&self, tile: TileId) -> Result<Option<WaterMask>, DataError> {
        for (folder, layer) in &self.layers {
            if !(layer.min_level..=layer.max_level).contains(&tile.level) {
                continue;
            }
            let path = folder.join(format!("{}/{}/{}.bin", tile.level, tile.x, tile.y));
            if let Some(bytes) = read_optional(&path)? {
                return WaterMask::decode(&bytes)
                    .map(Some)
                    .map_err(|detail| DataError::InvalidContent { path, detail });
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};

    const COAST_LONGITUDE: f64 = -34.9;

    fn write_layer(folder: &Folder, name: &str, min_level: u8, max_level: u8) {
        folder.write(
            &format!("{name}/metadata.json"),
            format!(
                r#"{{"source":"s","attribution":"a","min_level":{min_level},"max_level":{max_level},"tile_samples":257,"encoding":"zlib-u8","classes":{{"land":0}}}}"#
            )
            .as_bytes(),
        );
    }

    fn write_tile(folder: &Folder, name: &str, tile: TileId, class: impl Fn(f64) -> u8) {
        let raw: Vec<u8> = (0..SAMPLE_COUNT)
            .map(|index| {
                let fraction = (index % TILE_SAMPLES) as f64 / TILE_CELLS as f64;
                class(tile.bounds().longitude(fraction))
            })
            .collect();
        folder.write(
            &format!("{name}/{}/{}/{}.bin", tile.level, tile.x, tile.y),
            &deflate(&raw),
        );
    }

    fn open(folder: &Folder) -> WaterStore {
        WaterStore::open(&folder.0.join("global"), &folder.0.join("regions")).unwrap()
    }

    #[test]
    fn regions_refine_the_global_mask_and_parents_fill_the_rest() {
        let folder = Folder::new();
        write_layer(&folder, "global", 0, 0);
        write_tile(&folder, "global", TileId::new(0, 0, 0), |_| 1);
        write_layer(&folder, "regions/recife/water", 8, 8);
        let regional = TileId::containing(8, -8.05, COAST_LONGITUDE);
        write_tile(&folder, "regions/recife/water", regional, |longitude| {
            if longitude < COAST_LONGITUDE { 3 } else { 1 }
        });
        let store = open(&folder);
        assert_eq!(
            store.class_at(-8.05, -35.0).unwrap(),
            Some(WaterClass::River)
        );
        assert_eq!(
            store.class_at(-8.05, -34.8).unwrap(),
            Some(WaterClass::Ocean)
        );
        assert_eq!(
            store.class_at(-20.0, -100.0).unwrap(),
            Some(WaterClass::Ocean)
        );
        assert_eq!(store.class_at(-20.0, 100.0).unwrap(), None);

        let deep = TileId::containing(11, -8.05, -35.0);
        let loaded = store.load(deep).unwrap().unwrap();
        assert_eq!(loaded.source_level, 8);
        assert_eq!(loaded.mask.at(0, 128), WaterClass::River);
        let outside = store.load(TileId::containing(8, 40.0, -100.0));
        assert_eq!(outside.unwrap().unwrap().source_level, 0);
    }

    #[test]
    fn parents_are_resampled_without_mixing_classes() {
        let folder = Folder::new();
        write_layer(&folder, "global", 0, 0);
        let root = TileId::new(0, 0, 0);
        write_tile(&folder, "global", root, |longitude| {
            if longitude < -90.0 { 0 } else { 255 }
        });
        let store = open(&folder);
        let children = root.children();
        let west = store.load(children[0]).unwrap().unwrap().mask;
        let east = store.load(children[1]).unwrap().unwrap().mask;
        assert_eq!(west.at(254, 9), WaterClass::Land);
        assert_eq!(west.at(256, 9), WaterClass::Unknown);
        assert!(east.classes.iter().all(|c| *c == WaterClass::Unknown));
    }

    #[test]
    fn no_data_is_none_and_bad_data_is_an_error() {
        let folder = Folder::new();
        assert!(open(&folder).load(TileId::new(3, 1, 1)).unwrap().is_none());
        write_layer(&folder, "global", 0, 0);
        folder.write("global/0/0/0.bin", &deflate(&[9; SAMPLE_COUNT]));
        assert!(matches!(
            open(&folder).load(TileId::new(0, 0, 0)),
            Err(DataError::InvalidContent { .. })
        ));
        folder.write("global/metadata.json", b"{");
        assert!(matches!(
            WaterStore::open(&folder.0.join("global"), &folder.0.join("regions")),
            Err(DataError::InvalidMetadata { .. })
        ));
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_masks_know_the_capibaribe_and_the_open_sea() {
        let data = real_data();
        let store = WaterStore::open(&data.join("water"), &data.join("regions")).unwrap();
        let class = |latitude, longitude| store.class_at(latitude, longitude).unwrap();
        assert_eq!(class(-8.06, -34.875), Some(WaterClass::River));
        assert_eq!(class(-8.1, -34.7), Some(WaterClass::Ocean));
        assert_eq!(class(-8.0476, -34.95), Some(WaterClass::Land));
        assert_eq!(class(0.0, -25.0), Some(WaterClass::Ocean));
        assert_eq!(class(51.5, -0.12), Some(WaterClass::Land));
        assert_eq!(class(-90.0, 0.0), Some(WaterClass::Land));
    }
}
