use std::collections::HashMap;
use std::fmt;
use std::io::{ErrorKind, Read};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use flate2::read::ZlibDecoder;
use serde::Deserialize;

use crate::tile::{TILE_CELLS, TILE_SAMPLES, TileId};
use crate::water::{WaterClass, WaterMask};

const SAMPLE_COUNT: usize = TILE_SAMPLES * TILE_SAMPLES;
const DECODED_BYTES: usize = SAMPLE_COUNT * 2;
const PLAUSIBLE_ELEVATIONS_M: RangeInclusive<i16> = -11_500..=9_000;
const CACHED_TILES: usize = 96;
const UNSURVEYED_WATER_BED_M: i16 = -2;
const LOWEST_SHORE_M: i16 = 2;
const SHORE_CELLS: usize = 8;

pub const LOWEST_ELEVATION_M: f64 = -11_000.0;
pub const HIGHEST_ELEVATION_M: f64 = 9_000.0;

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

    fn touches(&self, tile: TileId) -> bool {
        let area = tile.bounds();
        self.bounds.is_none_or(|[west, south, east, north]| {
            west < area.east() && area.west < east && south < area.north && area.south() < north
        })
    }

    fn has_level(&self, level: u8) -> bool {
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

#[derive(Clone, Debug, PartialEq)]
pub struct Heightfield {
    samples: Vec<i16>,
    step_m: f32,
}

impl Heightfield {
    pub fn flat() -> Self {
        Self {
            samples: vec![0; SAMPLE_COUNT],
            step_m: 1.0,
        }
    }

    pub fn from_fn(height: impl Fn(usize, usize) -> f32) -> Self {
        let heights: Vec<f32> = (0..SAMPLE_COUNT)
            .map(|index| height(index % TILE_SAMPLES, index / TILE_SAMPLES))
            .collect();
        let step_m = if heights.iter().all(|height| height.fract() == 0.0) {
            1.0
        } else {
            let largest = heights
                .iter()
                .fold(0.0_f32, |a, height| a.max(height.abs()));
            largest / f32::from(i16::MAX)
        };
        Self {
            samples: heights
                .iter()
                .map(|height| (height / step_m).round() as i16)
                .collect(),
            step_m,
        }
    }

    pub fn decode(compressed: &[u8]) -> Result<Self, String> {
        let mut raw = Vec::with_capacity(DECODED_BYTES);
        ZlibDecoder::new(compressed)
            .take(DECODED_BYTES as u64 + 1)
            .read_to_end(&mut raw)
            .map_err(|error| format!("falha ao descompactar ({error})"))?;
        if raw.len() != DECODED_BYTES {
            return Err(format!("esperados {DECODED_BYTES} bytes de amostras"));
        }
        let samples = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| i16::from_le_bytes(*pair))
            .collect::<Vec<_>>();
        if let Some(height) = samples.iter().find(|h| !PLAUSIBLE_ELEVATIONS_M.contains(h)) {
            return Err(format!("altitude impossível de {height} m"));
        }
        Ok(Self {
            samples,
            step_m: 1.0,
        })
    }

    fn lower_under_water(&mut self, mask: &WaterMask) {
        for (height, class) in self.samples.iter_mut().zip(mask.classes()) {
            let is_water = matches!(
                class,
                WaterClass::Ocean | WaterClass::River | WaterClass::Lake
            );
            if is_water && *height == 0 {
                *height = UNSURVEYED_WATER_BED_M;
            }
        }
    }

    fn raise_shore(&mut self, mask: &WaterMask) {
        for (index, class) in mask.classes().iter().enumerate() {
            let is_low_land = *class == WaterClass::Land && self.samples[index] < LOWEST_SHORE_M;
            if is_low_land && is_near_ocean(mask, index % TILE_SAMPLES, index / TILE_SAMPLES) {
                self.samples[index] = LOWEST_SHORE_M;
            }
        }
    }

    pub fn at(&self, column: usize, row: usize) -> f32 {
        f32::from(self.samples[row * TILE_SAMPLES + column]) * self.step_m
    }

    pub fn sample(&self, column_fraction: f64, row_fraction: f64) -> f64 {
        let column = column_fraction.clamp(0.0, 1.0) * TILE_CELLS as f64;
        let row = row_fraction.clamp(0.0, 1.0) * TILE_CELLS as f64;
        let left = (column as usize).min(TILE_CELLS - 1);
        let top = (row as usize).min(TILE_CELLS - 1);
        let (u, v) = (column - left as f64, row - top as f64);
        let at = |right: usize, down: usize| f64::from(self.at(left + right, top + down));
        let (north_east, south_west) = (at(1, 0), at(0, 1));
        if u + v <= 1.0 {
            let corner = at(0, 0);
            corner + u * (north_east - corner) + v * (south_west - corner)
        } else {
            let corner = at(1, 1);
            corner + (1.0 - u) * (south_west - corner) + (1.0 - v) * (north_east - corner)
        }
    }

    pub fn range(&self) -> (f32, f32) {
        let (lowest, highest) = self
            .samples
            .iter()
            .fold((i16::MAX, i16::MIN), |(lowest, highest), sample| {
                (lowest.min(*sample), highest.max(*sample))
            });
        (
            f32::from(lowest) * self.step_m,
            f32::from(highest) * self.step_m,
        )
    }

    pub fn simplification_error(&self, columns: usize, rows: usize) -> (f64, f64) {
        let mut largest = 0.0_f32;
        let mut squares = 0.0_f64;
        for top in (0..TILE_CELLS).step_by(rows) {
            for left in (0..TILE_CELLS).step_by(columns) {
                let corner = |right: usize, down: usize| self.at(left + right, top + down);
                let north_west = corner(0, 0);
                let north_east = corner(columns, 0);
                let south_west = corner(0, rows);
                let south_east = corner(columns, rows);
                for down in 0..rows {
                    let v = down as f32 / rows as f32;
                    for right in 0..columns {
                        let u = right as f32 / columns as f32;
                        let simplified = if u + v <= 1.0 {
                            north_west
                                + u * (north_east - north_west)
                                + v * (south_west - north_west)
                        } else {
                            south_east
                                + (1.0 - u) * (south_west - south_east)
                                + (1.0 - v) * (north_east - south_east)
                        };
                        let error = (simplified - corner(right, down)).abs();
                        largest = largest.max(error);
                        squares += f64::from(error * error);
                    }
                }
            }
        }
        let typical = (squares / (TILE_CELLS * TILE_CELLS) as f64).sqrt();
        (typical, f64::from(largest))
    }

    fn resampled(&self, own: TileId, target: TileId) -> Self {
        let (own, target) = (own.bounds(), target.bounds());
        let ratio = target.size / own.size;
        let left = (target.west - own.west) / own.size;
        let top = (own.north - target.north) / own.size;
        Self::from_fn(|column, row| {
            self.sample(
                left + ratio * column as f64 / TILE_CELLS as f64,
                top + ratio * row as f64 / TILE_CELLS as f64,
            ) as f32
        })
    }
}

pub struct LoadedHeights {
    pub heightfield: Arc<Heightfield>,
    pub source_level: Option<u8>,
    pub error: Option<TerrainError>,
}

type CacheEntry = (u64, Option<Arc<Heightfield>>);

pub struct TerrainStore {
    folders: Vec<PathBuf>,
    catalog: TerrainCatalog,
    cache: Mutex<(u64, HashMap<TileId, CacheEntry>)>,
}

impl TerrainStore {
    pub fn open(global: &Path, regions: &Path) -> Result<Self, TerrainError> {
        let mut folders = vec![global.to_path_buf()];
        folders.extend(region_folders(regions)?);
        let mut store = Self {
            folders: Vec::new(),
            catalog: TerrainCatalog::default(),
            cache: Mutex::default(),
        };
        for folder in folders {
            if let Some(metadata) = read_metadata(&folder)? {
                store.folders.push(folder);
                store.catalog.layers.push(metadata);
            }
        }
        Ok(store)
    }

    pub fn catalog(&self) -> &TerrainCatalog {
        &self.catalog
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
        for (folder, layer) in self.folders.iter().zip(&self.catalog.layers) {
            if layer.has_level(tile.level)
                && layer.touches(tile)
                && let Some(mut heights) = read_tile(folder, tile)?
            {
                if let Some(mask) = read_water_mask(&folder.with_file_name("water"), tile)? {
                    heights.lower_under_water(&mask);
                    if layer.bounds.is_some() {
                        heights.raise_shore(&mask);
                    }
                }
                return Ok(Some(Arc::new(heights)));
            }
        }
        Ok(None)
    }
}

fn is_near_ocean(mask: &WaterMask, column: usize, row: usize) -> bool {
    let around =
        |center: usize| center.saturating_sub(SHORE_CELLS)..=(center + SHORE_CELLS).min(TILE_CELLS);
    around(row).any(|row| around(column).any(|column| mask.at(column, row) == WaterClass::Ocean))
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

fn parse_metadata(bytes: &[u8]) -> Result<TerrainMetadata, TerrainError> {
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

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Write;
    use std::sync::atomic::{AtomicU32, Ordering};

    use flate2::Compression;
    use flate2::write::ZlibEncoder;

    use super::*;

    pub struct Fixture(pub PathBuf);

    impl Fixture {
        pub fn new(max_level: u8) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let root = std::env::temp_dir().join(format!(
                "earth-core-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(
                root.join("metadata.json"),
                format!(
                    r#"{{"source":"test","attribution":"test","min_level":0,"max_level":{max_level},"tile_samples":257,"encoding":"zlib-i16le"}}"#
                ),
            )
            .unwrap();
            Self(root)
        }

        pub fn store(&self) -> TerrainStore {
            TerrainStore::open(&self.0, &self.0.join("regions")).unwrap()
        }

        pub fn write(&self, tile: TileId, height: impl Fn(f64, f64) -> i16) {
            let folder = self.0.join(tile.level.to_string()).join(tile.x.to_string());
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("{}.bin", tile.y)), encode(tile, height)).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub fn encode(tile: TileId, height: impl Fn(f64, f64) -> i16) -> Vec<u8> {
        let bounds = tile.bounds();
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        for row in 0..TILE_SAMPLES {
            for column in 0..TILE_SAMPLES {
                let latitude = bounds.latitude(row as f64 / TILE_CELLS as f64);
                let longitude = bounds.longitude(column as f64 / TILE_CELLS as f64);
                encoder
                    .write_all(&height(latitude, longitude).to_le_bytes())
                    .unwrap();
            }
        }
        encoder.finish().unwrap()
    }

    #[test]
    fn decodes_row_major_north_to_south_west_to_east() {
        let tile = TileId::new(0, 1, 0);
        let field =
            Heightfield::decode(&encode(tile, |lat, lon| (lat * 100.0 - lon) as i16)).unwrap();
        assert_eq!(field.at(0, 0), 9000.0);
        assert_eq!(field.at(256, 0), 8820.0);
        assert_eq!(field.at(0, 256), -9000.0);
        assert_eq!(field.sample(0.5, 0.5), -90.0);
    }

    #[test]
    fn water_without_measured_depth_stays_below_the_tide() {
        let raw = |values: [u8; 4]| {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
            encoder
                .write_all(&values.repeat(SAMPLE_COUNT / 4 + 1)[..SAMPLE_COUNT])
                .unwrap();
            encoder.finish().unwrap()
        };
        let tile = TileId::new(0, 1, 0);
        let mask = WaterMask::decode(&raw([0, 1, 2, 3])).unwrap();
        let lowered = |height: i16| {
            let mut field = Heightfield::decode(&encode(tile, |_, _| height)).unwrap();
            field.lower_under_water(&mask);
            [0, 1, 2, 3].map(|column| field.at(column, 0))
        };
        assert_eq!(lowered(0), [0.0, -2.0, -2.0, -2.0]);
        assert_eq!(lowered(3), [3.0; 4]);
        assert_eq!(lowered(-4), [-4.0; 4]);
    }

    #[test]
    fn beaches_stay_above_the_tide_and_low_inland_ground_is_kept() {
        let classes: Vec<u8> = (0..SAMPLE_COUNT)
            .map(|index| u8::from(index % TILE_SAMPLES >= 100))
            .collect();
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&classes).unwrap();
        let mask = WaterMask::decode(&encoder.finish().unwrap()).unwrap();
        let mut field = Heightfield::flat();
        field.samples[95] = -30;
        field.samples[96] = 5;
        field.raise_shore(&mask);
        let heights = [50, 95, 96, 99, 100].map(|column| field.at(column, 0));
        assert_eq!(heights, [0.0, 2.0, 5.0, 2.0, 0.0]);
    }

    #[test]
    fn rejects_corrupt_and_wrong_sized_tiles() {
        assert!(Heightfield::decode(b"garbage").is_err());
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&[0; 100]).unwrap();
        assert!(Heightfield::decode(&encoder.finish().unwrap()).is_err());
    }

    #[test]
    fn neighbors_share_edge_samples() {
        let height = |lat: f64, lon: f64| (lat * 30.0 + (lon.to_radians().cos() * 500.0)) as i16;
        let tile = TileId::new(2, 7, 1);
        let east = tile.neighbor(1, 0).unwrap();
        let south = tile.neighbor(0, 1).unwrap();
        assert_eq!(east.x, 0);
        let [a, b, c] =
            [tile, east, south].map(|id| Heightfield::decode(&encode(id, height)).unwrap());
        for index in 0..TILE_SAMPLES {
            assert_eq!(a.at(256, index), b.at(0, index));
            assert_eq!(a.at(index, 256), c.at(index, 0));
        }
    }

    #[test]
    fn falls_back_to_nearest_ancestor_then_ellipsoid() {
        let fixture = Fixture::new(4);
        let ancestor = TileId::new(1, 2, 0);
        fixture.write(ancestor, |lat, _| (lat * 10.0) as i16);
        let store = fixture.store();

        let loaded = store.load(TileId::new(3, 9, 2));
        assert_eq!(loaded.source_level, Some(1));
        let expected = TileId::new(3, 9, 2).bounds().latitude(0.5) * 10.0;
        assert!((loaded.heightfield.sample(0.5, 0.5) - expected).abs() < 1.0);

        let missing = store.load(TileId::new(3, 0, 0));
        assert_eq!(missing.source_level, None);
        assert_eq!(*missing.heightfield, Heightfield::flat());
        assert!(missing.error.is_none());
    }

    #[test]
    fn reports_corrupt_tile_and_uses_ancestor() {
        let fixture = Fixture::new(1);
        fixture.write(TileId::new(0, 0, 0), |_, _| 42);
        fixture.write(TileId::new(1, 0, 0), |_, _| 7);
        std::fs::write(fixture.0.join("1/0/0.bin"), b"garbage").unwrap();
        let store = fixture.store();
        let loaded = store.load(TileId::new(1, 0, 0));
        assert_eq!(loaded.source_level, Some(0));
        assert_eq!(loaded.heightfield.at(3, 3), 42.0);
        assert!(loaded.error.is_some());
    }

    #[test]
    fn keeps_reporting_a_corrupt_tile_after_a_neighbor_read_it() {
        let fixture = Fixture::new(0);
        let tile = TileId::new(0, 0, 0);
        fixture.write(tile, |_, _| 1);
        std::fs::write(fixture.0.join("0/0/0.bin"), b"garbage").unwrap();
        let store = fixture.store();
        assert!(store.read(tile).is_err());
        assert!(store.load(tile).error.is_some());
        fixture.write(tile, |_, _| 1);
        assert_eq!(store.load(tile).source_level, Some(0));
    }

    #[test]
    fn rejects_heights_that_do_not_exist_on_earth() {
        let tile = TileId::new(0, 0, 0);
        for height in [-32_768, 32_767, 9_500, -12_000] {
            assert!(Heightfield::decode(&encode(tile, |_, _| height)).is_err());
        }
        for height in [-10_935, 8_849, 0] {
            assert!(Heightfield::decode(&encode(tile, |_, _| height)).is_ok());
        }
    }

    #[test]
    fn samples_the_same_triangles_that_are_drawn() {
        let field = Heightfield::from_fn(|column, row| match (column, row) {
            (0, 0) | (1, 1) => 100.0,
            _ => 0.0,
        });
        let cell = 1.0 / TILE_CELLS as f64;
        assert_eq!(field.sample(0.5 * cell, 0.5 * cell), 0.0);
        assert_eq!(field.sample(0.25 * cell, 0.25 * cell), 50.0);
        assert_eq!(field.sample(0.75 * cell, 0.75 * cell), 50.0);
    }

    #[test]
    fn regions_add_detail_only_inside_their_bounds() {
        let fixture = Fixture::new(0);
        fixture.write(TileId::new(0, 0, 0), |_, _| 5);
        fixture.write(TileId::new(0, 1, 0), |_, _| 5);
        let region = Fixture(fixture.0.join("regions/sample/terrain"));
        let inside = TileId::containing(2, -8.05, -34.9);
        region.write(inside, |_, _| 77);
        std::fs::write(
            region.0.join("metadata.json"),
            r#"{"source":"r","attribution":"r","min_level":2,"max_level":2,"tile_samples":257,"encoding":"zlib-i16le","bounds":[-35.4,-8.6,-34.7,-7.5]}"#,
        )
        .unwrap();
        let store = fixture.store();
        let catalog = store.catalog();
        assert_eq!(catalog.finest_level(-8.05, -34.9), Some(2));
        assert_eq!(catalog.finest_level(20.0, 80.0), Some(0));
        assert!(catalog.can_refine(TileId::new(0, 0, 0)));
        assert!(!catalog.can_refine(TileId::new(0, 1, 0)));
        assert!(!catalog.can_refine(inside));
        assert_eq!(store.load(inside).source_level, Some(2));
        assert_eq!(store.load(inside).heightfield.at(1, 1), 77.0);
        let outside = store.load(TileId::containing(2, 20.0, -100.0));
        assert_eq!(outside.source_level, Some(0));
    }

    #[test]
    fn missing_metadata_means_no_terrain() {
        let store = TerrainStore::open(Path::new("missing"), Path::new("missing")).unwrap();
        assert!(store.catalog().layers.is_empty());
        assert_eq!(store.load(TileId::new(0, 0, 0)).source_level, None);
    }

    #[test]
    fn rejects_incompatible_metadata() {
        let json = br#"{"source":"a","attribution":"b","min_level":0,"max_level":7,"tile_samples":65,"encoding":"zlib-i16le"}"#;
        assert!(parse_metadata(json).is_err());
    }
}
