use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use super::catalog::parse_metadata;
use super::grading::Grading;
use super::{Heightfield, TerrainCatalog, TerrainError, TerrainMetadata};
use crate::streets::RoadNetwork;
use crate::tile::TileId;
use crate::water::WaterMask;

const CACHED_TILES: usize = 96;

pub struct LoadedHeights {
    pub heightfield: Arc<Heightfield>,
    pub source_level: Option<u8>,
    pub error: Option<TerrainError>,
}

type CacheEntry = (u64, Option<Arc<Heightfield>>);

pub struct TerrainStore {
    folders: Vec<PathBuf>,
    water_folders: Vec<PathBuf>,
    catalog: TerrainCatalog,
    cache: Mutex<(u64, HashMap<TileId, CacheEntry>)>,
    grading: Grading,
    roads: Option<Arc<RoadNetwork>>,
}

impl TerrainStore {
    pub fn open(global: &Path, regions: &Path) -> Result<Self, TerrainError> {
        let mut folders = vec![global.to_path_buf()];
        let replacement = std::env::var_os("EARTH_GROUND").map(PathBuf::from);
        folders.extend(region_folders(regions)?);
        let mut store = Self {
            folders: Vec::new(),
            water_folders: Vec::new(),
            catalog: TerrainCatalog::default(),
            cache: Mutex::default(),
            grading: Grading::default(),
            roads: None,
        };
        let streets =
            std::env::var_os("EARTH_STREETS").map_or_else(|| regions.to_path_buf(), PathBuf::from);
        store.grading = Grading::open(&streets);
        store.roads = RoadNetwork::open(&streets).ok().map(Arc::new);
        for installed in folders {
            let water = installed.with_file_name("water");
            let folder = replaced(installed, regions, replacement.as_deref());
            if let Some(metadata) = read_metadata(&folder)? {
                store.water_folders.push(water);
                store.folders.push(folder);
                store.catalog.layers.push(metadata);
            }
        }
        Ok(store)
    }

    pub fn catalog(&self) -> &TerrainCatalog {
        &self.catalog
    }

    pub fn roads(&self) -> Option<&Arc<RoadNetwork>> {
        self.roads.as_ref()
    }

    pub fn load(&self, tile: TileId) -> LoadedHeights {
        let mut error = None;
        let mut candidate = Some(tile);
        while let Some(id) = candidate {
            match self.read(id) {
                Ok(Some(found)) => {
                    let heightfield = if id == tile {
                        found
                    } else {
                        Arc::new(found.resampled(id, tile))
                    };
                    return LoadedHeights {
                        heightfield,
                        source_level: Some(id.level),
                        error,
                    };
                }
                Ok(None) => {}
                Err(failure) => {
                    error.get_or_insert(failure);
                }
            }
            candidate = id.parent();
        }
        LoadedHeights {
            heightfield: Arc::new(Heightfield::flat()),
            source_level: None,
            error,
        }
    }

    pub fn read(&self, tile: TileId) -> Result<Option<Arc<Heightfield>>, TerrainError> {
        if let Some(entry) = self.cached(tile) {
            return Ok(entry);
        }
        let heights = self.read_from_disk(tile)?;
        self.remember(tile, heights.clone());
        Ok(heights)
    }

    fn cached(&self, tile: TileId) -> Option<Option<Arc<Heightfield>>> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let (clock, entries) = &mut *cache;
        *clock += 1;
        entries.get_mut(&tile).map(|(used, heights)| {
            *used = *clock;
            heights.clone()
        })
    }

    fn remember(&self, tile: TileId, heights: Option<Arc<Heightfield>>) {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let (clock, entries) = &mut *cache;
        entries.insert(tile, (*clock, heights));
        if entries.len() > CACHED_TILES
            && let Some(oldest) = entries.iter().min_by_key(|(_, e)| e.0).map(|(id, _)| *id)
        {
            entries.remove(&oldest);
        }
    }

    fn read_from_disk(&self, tile: TileId) -> Result<Option<Arc<Heightfield>>, TerrainError> {
        let folders = self.folders.iter().zip(&self.water_folders);
        for ((folder, water), layer) in folders.zip(&self.catalog.layers) {
            if layer.has_level(tile.level)
                && layer.touches(tile)
                && let Some(mut heights) = read_tile(folder, tile)?
            {
                if let Some(mask) = read_water_mask(water, tile)? {
                    heights.lower_under_water(&mask);
                    heights.level_lakes(&mask);
                    if layer.bounds.is_some() {
                        heights.raise_shore(&mask);
                    }
                }
                self.grading.apply(tile, &mut heights)?;
                return Ok(Some(Arc::new(heights)));
            }
        }
        Ok(None)
    }
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, TerrainError> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(TerrainError::Read {
            path: path.to_path_buf(),
            detail: error.to_string(),
        }),
    }
}

fn read_tile(folder: &Path, tile: TileId) -> Result<Option<Heightfield>, TerrainError> {
    read_decoded(folder, tile, Heightfield::decode)
}

fn read_water_mask(folder: &Path, tile: TileId) -> Result<Option<WaterMask>, TerrainError> {
    read_decoded(folder, tile, WaterMask::decode)
}

fn read_decoded<T>(
    folder: &Path,
    tile: TileId,
    decode: impl Fn(&[u8]) -> Result<T, String>,
) -> Result<Option<T>, TerrainError> {
    let path = folder
        .join(tile.level.to_string())
        .join(tile.x.to_string())
        .join(format!("{}.bin", tile.y));
    read_optional(&path)?
        .map(|bytes| decode(&bytes))
        .transpose()
        .map_err(|detail| TerrainError::InvalidTile { path, detail })
}

fn read_metadata(folder: &Path) -> Result<Option<TerrainMetadata>, TerrainError> {
    read_optional(&folder.join("metadata.json"))?
        .map(|bytes| parse_metadata(&bytes))
        .transpose()
}

fn replaced(folder: PathBuf, regions: &Path, replacement: Option<&Path>) -> PathBuf {
    let Some((data, inside)) = replacement.zip(folder.strip_prefix(regions).ok()) else {
        return folder;
    };
    let newer = data.join("regions").join(inside);
    if newer.join("metadata.json").is_file() {
        newer
    } else {
        folder
    }
}

fn region_folders(regions: &Path) -> Result<Vec<PathBuf>, TerrainError> {
    let failure = |error: std::io::Error| TerrainError::Read {
        path: regions.to_path_buf(),
        detail: error.to_string(),
    };
    let entries = match std::fs::read_dir(regions) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(failure(error)),
    };
    let mut folders = entries
        .map(|entry| entry.map(|found| found.path().join("terrain")))
        .collect::<Result<Vec<_>, _>>()
        .map_err(failure)?;
    folders.sort();
    Ok(folders)
}
