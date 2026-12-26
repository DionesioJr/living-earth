use super::lettering::strokes;
use super::{Material, Reach, Remarkable, RemarkableMesh, RemarkableStore};
use crate::tile::TileId;

fn building() -> Remarkable {
    serde_json::from_value(serde_json::json!({
        "name": "teste",
        "anchor": [-34.875, -8.07],
        "heading": 25.0,
        "base_m": 1.7,
        "replaces": ["antigo"],
        "parts": [
            {"kind": "grid", "material": "matte", "color": "#ffffff", "lean": -0.6, "is_solid": true,
             "u": [0.0, 44.0], "face": 11.0, "depth": -2.0, "z": 8.0, "rows": 5, "row_height": 3.2,
             "cell_width": 4.4, "fin": 0.3, "slab": 0.4, "glass": "#203040", "rail": "#a0c0c0"},
            {"kind": "sign", "material": "sign", "color": "#102060", "reach": "middle", "text": "NOVOTEL",
             "at": [0.0, 0.0, 20.0], "facing": "-u", "height": 2.0, "stroke": 0.3}
        ]
    }))
    .unwrap()
}

fn mesh(detail: Reach) -> RemarkableMesh {
    let tile = TileId::containing(14, -8.07, -34.875);
    RemarkableMesh::build(tile, &[&building()], detail, &|_, _| 0.0)
}

#[test]
fn detail_falls_with_distance_and_glass_comes_last() {
    let [near, middle, far] = [Reach::Near, Reach::Middle, Reach::Far].map(mesh);
    assert!(near.indices.len() > middle.indices.len());
    assert!(middle.indices.len() > far.indices.len());
    assert!((near.glass_from as usize) < near.indices.len());
    assert_eq!(far.glass_from as usize, far.indices.len());
    let is_glass = |index: &u32| near.vertices[*index as usize].color[3] == Material::Glass as u8;
    assert!(
        near.indices[near.glass_from as usize..]
            .iter()
            .all(is_glass)
    );
    assert!(
        !near.indices[..near.glass_from as usize]
            .iter()
            .any(is_glass)
    );
}

#[test]
fn the_grid_has_one_room_per_cell_and_leans_as_a_parallelogram() {
    let far = mesh(Reach::Far);
    let rooms: Vec<_> = far
        .vertices
        .iter()
        .filter(|vertex| vertex.color[3] == Material::Room as u8)
        .collect();
    assert_eq!(rooms.len(), 10 * 5 * 4);
    let [bottom_left, _, _, top_left] = [0, 1, 2, 3].map(|index| rooms[index].position);
    let heading = 25.0_f32.to_radians();
    let along = |point: [f32; 3]| point[0] * heading.sin() + point[1] * heading.cos();
    let rise = top_left[2] - bottom_left[2];
    let shift = along(top_left) - along(bottom_left);
    assert!((shift / rise + 0.6).abs() < 0.01, "{shift} {rise}");
}

#[test]
fn every_letter_and_digit_has_strokes() {
    for letter in ('A'..='Z').chain('0'..='9') {
        assert!(!strokes(letter).is_empty(), "{letter}");
    }
}

#[test]
fn a_building_is_found_in_the_tile_of_its_anchor() {
    let folder = std::env::temp_dir().join(format!("earth-remarkable-{}", std::process::id()));
    let data = folder.join("recife").join("remarkable_buildings");
    std::fs::create_dir_all(&data).unwrap();
    let file = serde_json::json!({
        "attribution": "teste",
        "buildings": [{"name": "teste", "anchor": [-34.875, -8.07], "heading": 0.0, "base_m": 0.0,
                       "replaces": ["antigo"], "parts": []}]
    });
    std::fs::write(data.join("buildings.json"), file.to_string()).unwrap();
    let store = RemarkableStore::open(&folder).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    let tile = TileId::containing(14, -8.07, -34.875);
    assert!(store.covers(tile));
    assert!(!store.covers(TileId::containing(14, -8.2, -34.875)));
    assert!(store.replaced().contains("antigo"));
}
