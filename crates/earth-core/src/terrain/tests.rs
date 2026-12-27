use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use flate2::Compression;
use flate2::write::ZlibEncoder;

use super::catalog::parse_metadata;
use super::*;
use crate::tile::{TILE_CELLS, TileId};
use crate::water::WaterMask;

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
    let field = Heightfield::decode(&encode(tile, |lat, lon| (lat * 100.0 - lon) as i16)).unwrap();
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
    assert_eq!(lowered(-1), [-1.0, -2.0, -2.0, -2.0]);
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
fn lakes_above_the_tide_lie_flat_and_rivers_keep_their_slope() {
    let classes: Vec<u8> = (0..SAMPLE_COUNT)
        .map(|index| match (index % TILE_SAMPLES, index / TILE_SAMPLES) {
            (0..10, 0..10) => 2,
            (20..30, 0..10) => 3,
            _ => 0,
        })
        .collect();
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&classes).unwrap();
    let mask = WaterMask::decode(&encoder.finish().unwrap()).unwrap();
    let mut field = Heightfield::flat();
    for row in 0..10 {
        for column in 0..30 {
            field.samples[row * TILE_SAMPLES + column] = if row == 3 {
                86
            } else {
                65 + (column / 20) as i16
            };
        }
    }
    let before = field.at(25, 3);
    field.level_lakes(&mask);
    assert!((0..10).all(|column| field.at(column, 3) == 65.0));
    assert_eq!(field.at(25, 3), before);
    assert_eq!(field.at(15, 3), 86.0);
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
    let [a, b, c] = [tile, east, south].map(|id| Heightfield::decode(&encode(id, height)).unwrap());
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
