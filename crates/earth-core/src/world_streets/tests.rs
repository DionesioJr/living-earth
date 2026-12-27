use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;

use super::*;
use crate::data_file::tests::Folder;

fn number(out: &mut Vec<u8>, mut value: u64) {
    while value >= 128 {
        out.push((value & 127) as u8 | 128);
        value >>= 7;
    }
    out.push(value as u8);
}

fn signed(out: &mut Vec<u8>, value: i64) {
    number(out, ((value << 1) ^ (value >> 63)) as u64);
}

fn cell_file(cell: u16, raw: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(raw).unwrap();
    let packed = encoder.finish().unwrap();
    let mut file = MAGIC.to_vec();
    file.extend(1_u16.to_le_bytes());
    file.extend(cell.to_le_bytes());
    file.extend((6 + ENTRY_BYTES as u32).to_le_bytes());
    file.extend((packed.len() as u32).to_le_bytes());
    file.extend(packed);
    file
}

fn store(folder: &Folder) -> WorldStreetStore {
    folder.write(
        "metadata.json",
        br#"{"source":"s","attribution":"a","license":"ODbL-1.0","encoding":"zlib-binary"}"#,
    );
    WorldStreetStore::open(&folder.0).unwrap().unwrap()
}

fn path_of(group: &str, file_level: u8, tile: TileId) -> (String, u16) {
    let shift = tile.level - file_level;
    let mask = (1 << shift) - 1;
    let cell = (tile.x & mask) | (tile.y & mask) << shift;
    (
        format!("{group}/{}/{}.bin", tile.x >> shift, tile.y >> shift),
        cell as u16,
    )
}

#[test]
fn a_missing_folder_means_no_world_streets() {
    let folder = Folder::new();
    assert!(WorldStreetStore::open(&folder.0).unwrap().is_none());
}

#[test]
fn reads_a_road_with_its_name_direction_and_bridge() {
    let folder = Folder::new();
    let tile = TileId::containing(NEAR_LEVEL, 48.8566, 2.3522);
    let origin = cell_origin(tile);
    let mut raw = vec![2, ONEWAY | BRIDGE, 4];
    raw.extend(b"Pont");
    number(&mut raw, 2);
    for delta in [100, -200, 50, 0] {
        signed(&mut raw, delta);
    }
    let (path, cell) = path_of("near", NEAR_FILE_LEVEL, tile);
    folder.write(&path, &cell_file(cell, &raw));
    let streets = store(&folder).roads(tile).unwrap();
    assert_eq!(streets.len(), 1);
    let street = &streets[0];
    assert_eq!(street.class, StreetClass::Primary);
    assert_eq!(street.name.as_deref(), Some("Pont"));
    assert!(street.oneway && street.bridge && !street.tunnel);
    assert_eq!(
        street.points,
        [
            degrees([origin[0] + 100, origin[1] - 200]),
            degrees([origin[0] + 150, origin[1] - 200])
        ]
    );
    assert!(
        store(&folder)
            .roads(tile.neighbor(1, 0).unwrap())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn reads_trails_and_sidewalks_with_their_surface() {
    let folder = Folder::new();
    let tile = TileId::containing(NEAR_LEVEL, -8.47, -35.73);
    let mut raw = Vec::new();
    for (rank, attributes) in [(9, 3 << SURFACE_SHIFT), (10, 0), (11, 0)] {
        raw.extend([rank, attributes, 0]);
        number(&mut raw, 2);
        for delta in [100, -200, 50, 0] {
            signed(&mut raw, delta);
        }
    }
    let (path, cell) = path_of("minor", NEAR_FILE_LEVEL, tile);
    folder.write(&path, &cell_file(cell, &raw));
    let streets = store(&folder).roads(tile).unwrap();
    let found: Vec<_> = streets
        .iter()
        .map(|street| (street.class, street.marks.surface.as_deref()))
        .collect();
    assert_eq!(
        found,
        [
            (StreetClass::Track, Some("gravel")),
            (StreetClass::Path, Some("paved")),
            (StreetClass::Path, None),
        ]
    );
}

#[test]
fn a_truncated_record_is_an_error_and_not_a_panic() {
    let folder = Folder::new();
    let tile = TileId::containing(NEAR_LEVEL, 0.01, 0.01);
    let (path, cell) = path_of("near", NEAR_FILE_LEVEL, tile);
    folder.write(&path, &cell_file(cell, &[0, 0, 9, b'a']));
    assert!(matches!(
        store(&folder).roads(tile),
        Err(DataError::InvalidContent { .. })
    ));
}

#[test]
fn reads_line_edges_and_furniture() {
    let folder = Folder::new();
    let tile = TileId::containing(LineLayer::Mid.level(), -33.9, 151.2);
    let origin = cell_origin(tile).map(|value| value.div_euclid(100));
    let mut raw = vec![0];
    number(&mut raw, 2);
    for value in [5, 2, 7, -7, 1, 0, 0, 3] {
        signed(&mut raw, value);
    }
    let (path, cell) = path_of("mid", 4, tile);
    folder.write(&path, &cell_file(cell, &raw));
    let edges = store(&folder).lines(LineLayer::Mid, tile).unwrap();
    assert_eq!(edges.len(), 2);
    assert_eq!(
        edges[1].ends,
        [
            degrees([(origin[0] + 7) * 100, (origin[1] - 7) * 100]),
            degrees([(origin[0] + 7) * 100, (origin[1] - 4) * 100])
        ]
    );
    let near = TileId::containing(NEAR_LEVEL, -33.9, 151.2);
    let mut raw = vec![0];
    signed(&mut raw, 10);
    signed(&mut raw, -10);
    let (path, cell) = path_of("furniture", NEAR_FILE_LEVEL, near);
    folder.write(&path, &cell_file(cell, &raw));
    let found = store(&folder).furniture(near).unwrap();
    assert_eq!(found[0].kind, FurnitureKind::Signal);
}

#[test]
fn roads_under_a_detailed_region_are_left_to_it() {
    let street = Street {
        id: 3,
        name: None,
        class: StreetClass::Trunk,
        bridge: false,
        tunnel: false,
        oneway: false,
        layer: 0,
        source_width_m: None,
        points: (0..7).map(|step| [f64::from(step), 0.0]).collect(),
        marks: Default::default(),
        axis: Vec::new(),
        before: None,
        after: None,
    };
    let kept = outside_of(vec![street], &[[1.5, -1.0, 4.5, 1.0]]);
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0].points, [[0.0, 0.0], [1.0, 0.0]]);
    assert_eq!(kept[1].points, [[5.0, 0.0], [6.0, 0.0]]);
}
