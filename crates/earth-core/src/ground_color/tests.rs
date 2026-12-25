use super::*;
use crate::data_file::tests::{Folder, real_data};

const METADATA: &[u8] = br#"{"attribution":"a","tile_pixels":512,"class_pixels":256,"fine_level":14,"far_level":12,"bounds":[-35.2,-8.4,-34.7,-7.8]}"#;

#[test]
fn paints_tiles_from_the_far_level_over_the_sand() {
    let folder = Folder::new();
    let tile = TileId::containing(12, -8.12, -34.9);
    folder.write("recife/ground_color/metadata.json", METADATA);
    folder.write(
        &format!("recife/ground_color/12/{}/{}.jpg", tile.x, tile.y),
        include_bytes!("tests/solid.jpg"),
    );
    let store = GroundColorStore::open(&folder.0).unwrap();
    for drawn in [tile, tile.children()[1], tile.parent().unwrap()] {
        let image = store.paint(drawn, None).unwrap().unwrap();
        let pixels = image.linear_pixels();
        let covered = pixels.iter().filter(|pixel| pixel[3] > 0.5).count();
        let expected = if drawn.level < 12 {
            pixels.len() / 4
        } else {
            pixels.len()
        };
        assert_eq!(covered, expected, "{drawn:?}");
    }
    assert!(
        store
            .paint(TileId::containing(9, -8.12, -34.9), None)
            .unwrap()
            .is_none()
    );
    assert_eq!(store.credits(-8.12, -34.9).count(), 1);
}

#[test]
fn class_bytes_become_one_weight_each_and_asphalt_none() {
    assert_eq!(weights_of(&[1, 4]), [0, 255, 0, 0, 0, 0, 0, 0]);
}

#[test]
#[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
fn real_ground_color_covers_the_airport_and_jaqueira() {
    let regions = std::env::var_os("EARTH_GROUND_COLOR")
        .map_or_else(|| real_data().join("regions"), std::path::PathBuf::from);
    let store = GroundColorStore::open(&regions).unwrap();
    assert!(store.detail_textures().is_some());
    for (latitude, longitude) in [(-8.1264, -34.9230), (-8.0372, -34.9031)] {
        let tile = store
            .tile(TileId::containing(14, latitude, longitude))
            .unwrap();
        assert!(tile.is_some_and(|tile| tile.class_weights.is_some()));
        let painted = store.paint(TileId::containing(12, latitude, longitude), None);
        assert!(painted.unwrap().is_some());
    }
}
