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
    let inland = TileId::containing(12, -8.0566, -34.959);
    let painted = atlas.paint(inland);
    assert_eq!(inland_at(&painted.image, inland, -8.0566, -34.959), 0);
}
