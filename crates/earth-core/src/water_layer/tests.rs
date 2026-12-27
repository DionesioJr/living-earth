use super::*;
use crate::data_file::tests::{Folder, deflate, real_data};
use crate::tile::TileId;

fn inland_at(image: &WaterImage, tile: TileId, latitude: f64, longitude: f64) -> u8 {
    if image.size == 1 {
        return image.mips[0][0];
    }
    let (column, row) = tile.bounds().fractions(latitude, longitude);
    let texel = |fraction: f64| ((fraction * image.size as f64) as usize).min(image.size - 1);
    image.mips[0][(texel(row) * image.size + texel(column)) * 2]
}

fn atlas(folder: &Folder) -> WaterAtlas {
    WaterAtlas::open(
        &folder.0.join("rivers"),
        &folder.0.join("water"),
        &folder.0.join("regions"),
    )
    .unwrap()
}

#[test]
fn paints_areas_with_holes_and_thin_lines_over_the_tile() {
    let folder = Folder::new();
    let tile = TileId::containing(12, -8.05, -34.9);
    let bounds = tile.bounds();
    let point =
        |column: f64, row: f64| format!("[{},{}]", bounds.longitude(column), bounds.latitude(row));
    let square = |from: f64, to: f64| {
        let corners = [(from, from), (to, from), (to, to), (from, to), (from, from)];
        corners.map(|(column, row)| point(column, row)).join(",")
    };
    let content = format!(
        r#"{{"rivers":[{{"id":1,"name":null,"class":"river","rank":1,"points":[{},{}]}}],"areas":[{{"id":2,"name":null,"class":"lake","rings":[[{}],[{}]]}}]}}"#,
        point(0.0, 0.9),
        point(1.0, 0.9),
        square(0.1, 0.5),
        square(0.2, 0.3),
    );
    folder.write(
        "regions/recife/rivers/metadata.json",
        br#"{"source":"s","attribution":"a","license":"l","levels":[14],"encoding":"zlib-json","bounds":[-35.4,-8.6,-34.7,-7.5]}"#,
    );
    let fine = TileId::containing(14, bounds.latitude(0.5), bounds.longitude(0.5));
    folder.write(
        &format!("regions/recife/rivers/14/{}/{}.bin", fine.x, fine.y),
        &deflate(content.as_bytes()),
    );
    let painted = atlas(&folder).paint(tile);
    assert!(painted.problem.is_none());
    let at = |column, row| {
        inland_at(
            &painted.image,
            tile,
            bounds.latitude(row),
            bounds.longitude(column),
        )
    };
    assert_eq!(at(0.4, 0.4), 255);
    assert_eq!(at(0.25, 0.25), 0);
    assert_eq!(at(0.7, 0.4), 0);
    assert!(at(0.7, 0.9) > 100);
    assert_eq!(painted.image.mips.len(), 10);
}

#[test]
fn paints_the_world_tile_that_holds_the_terrain_tile() {
    let folder = Folder::new();
    let tile = TileId::containing(12, 48.85, 2.35);
    let holder = TileId::containing(7, 48.85, 2.35);
    let bounds = tile.bounds();
    let middle = bounds.latitude(0.5);
    let content = format!(
        r#"{{"rivers":[{{"id":1,"name":"La Seine","class":"river","rank":5,"points":[[{},{middle}],[{},{middle}]]}}],"areas":[]}}"#,
        bounds.longitude(0.0),
        bounds.longitude(1.0),
    );
    folder.write(
        "rivers/metadata.json",
        br#"{"source":"s","attribution":"a","license":"l","levels":[3,7],"tiled_levels":[7],"encoding":"zlib-json"}"#,
    );
    folder.write(
        &format!("rivers/7/{}/{}.bin", holder.x, holder.y),
        &deflate(content.as_bytes()),
    );
    let atlas = atlas(&folder);
    let painted = atlas.paint(tile);
    assert!(painted.problem.is_none());
    assert!(inland_at(&painted.image, tile, middle, bounds.longitude(0.5)) > 100);
    let cell = atlas.name_cell(48.85, 2.35).unwrap();
    assert_eq!(atlas.names_around(cell)[0].name, "La Seine");
    folder.write(
        "regions/paris/rivers/metadata.json",
        br#"{"source":"s","attribution":"a","license":"l","levels":[14],"encoding":"zlib-json","bounds":[2.0,48.0,3.0,49.0]}"#,
    );
    assert!(self::atlas(&folder).names_around(cell).is_empty());
}

fn salt_at(image: &WaterImage, tile: TileId, latitude: f64, longitude: f64) -> u8 {
    let (column, row) = tile.bounds().fractions(latitude, longitude);
    let texel = |fraction: f64| ((fraction * image.size as f64) as usize).min(image.size - 1);
    image.mips[0][(texel(row) * image.size + texel(column)) * 2 + 1]
}

fn mouth_atlas(folder: &Folder, tile: TileId, ocean_from: usize) -> WaterAtlas {
    folder.write(
        "water/metadata.json",
        br#"{"source":"s","attribution":"a","min_level":12,"max_level":12,"tile_samples":257,"encoding":"zlib-u8","classes":{"land":0}}"#,
    );
    for offset in 0..2 {
        let raw: Vec<u8> = (0..257 * 257)
            .map(|index| {
                let (column, row) = (index % 257 + offset * 256, index / 257);
                match (column >= ocean_from, (100..150).contains(&row)) {
                    (true, _) => 1,
                    (false, true) => 3,
                    (false, false) => 0,
                }
            })
            .collect();
        let path = format!("water/12/{}/{}.bin", tile.x + offset as u32, tile.y);
        folder.write(&path, &deflate(&raw));
    }
    atlas(folder)
}

#[test]
fn a_river_reaches_the_sea_without_a_strip_of_beach() {
    for ocean_from in [128, 260] {
        let folder = Folder::new();
        let tile = TileId::containing(12, -8.05, -34.9);
        let atlas = mouth_atlas(&folder, tile, ocean_from);
        let painted = atlas.paint(tile);
        assert!(painted.problem.is_none());
        let bounds = tile.bounds();
        let salt = |column: usize, row: usize| {
            let at = |cell: usize| cell as f64 / 256.0;
            salt_at(
                &painted.image,
                tile,
                bounds.latitude(at(row)),
                bounds.longitude(at(column)),
            )
        };
        let last = ocean_from.min(256) - 1;
        assert!(salt(last, 125) > 170);
        assert!((140..190).contains(&salt(ocean_from - 6, 125)));
        let river = |column: usize| {
            let (latitude, longitude) = (
                bounds.latitude(125.0 / 256.0),
                bounds.longitude(column as f64 / 256.0),
            );
            inland_at(&painted.image, tile, latitude, longitude)
        };
        if ocean_from < 256 {
            assert!(river(ocean_from + 5) > 200);
            assert!((90..170).contains(&river(ocean_from + 20)));
            assert_eq!(river(ocean_from + 60), 0);
        }
        assert_eq!(salt(ocean_from - 30, 125), 0);
        assert_eq!(salt(ocean_from - 10, 50), 0);
    }
}

#[test]
fn without_data_the_tile_is_uniform_and_unknown() {
    let folder = Folder::new();
    let painted = atlas(&folder).paint(TileId::new(3, 1, 1));
    assert_eq!(painted.image, WaterImage::uniform(0, SEA_UNKNOWN));
}

#[test]
#[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
fn real_recife_rivers_are_painted_whatever_the_tide() {
    let data = real_data();
    let atlas = WaterAtlas::open(
        &data.join("rivers"),
        &data.join("water"),
        &data.join("regions"),
    )
    .unwrap();
    let tile = TileId::containing(12, -8.06, -34.875);
    let painted = atlas.paint(tile);
    assert!(painted.problem.is_none());
    assert!(inland_at(&painted.image, tile, -8.06, -34.875) > 200);
    let mouth = TileId::containing(12, -7.8431, -34.8420);
    let painted = atlas.paint(mouth);
    assert!(inland_at(&painted.image, mouth, -7.8433, -34.8420) > 200);
    assert!(salt_at(&painted.image, mouth, -7.8433, -34.8420) > 150);
    let inland = TileId::containing(12, -8.0566, -34.959);
    let painted = atlas.paint(inland);
    assert_eq!(inland_at(&painted.image, inland, -8.0566, -34.959), 0);
}
