use super::builder::{Builder, PLAIN, Point};
use super::*;
use crate::data_file::tests::{Folder, deflate};

const TILE: &[u8] = br#"{"floors":[{"kind":"marco_zero","rings":[[[-34.8714,-8.0634],[-34.8708,-8.0634],[-34.8708,-8.0628],[-34.8714,-8.0628]]]}],
"quays":[[[-34.8708,-8.0634],[-34.8708,-8.0628]]],"roses":[{"center":[-34.8711,-8.0631],"radius_m":21.0}],
"bridges":[{"home":true,"style":"nassau","rings":[[[-34.876,-8.064],[-34.874,-8.064],[-34.874,-8.0641],[-34.876,-8.0641]]],
"axis":[[-34.876,-8.06405],[-34.874,-8.06405]],"piers":[{"point":[-34.875,-8.06405],"along_m":110.0,"width_m":10.0}]}],
"objects":[{"kind":"rio_branco","point":[-34.87092,-8.06287]},{"kind":"lamp","point":[-34.875,-8.06405],"heading":90.0}]}"#;

fn a_tile() -> TileId {
    TileId::containing(14, -8.0631, -34.8711)
}

#[test]
fn reads_a_tile_and_builds_its_mesh() {
    let folder = Folder::new();
    let tile = a_tile();
    folder.write(
        "recife/city_details/metadata.json",
        br#"{"attribution":"a","level":14,"encoding":"zlib-json","bounds":[-34.9,-8.09,-34.86,-8.04]}"#,
    );
    folder.write(
        &format!("recife/city_details/{}/{}.bin", tile.x, tile.y),
        &deflate(TILE),
    );
    let store = CityDetailsStore::open(&folder.0).unwrap();
    assert!(store.covers(tile));
    let content = store.load(tile).unwrap();
    assert_eq!(content.objects[0].kind, PropKind::RioBranco);
    let mesh = DetailMesh::build(tile, &content, &|_, _| 2.0);
    assert!(mesh.indices.len() > 1_000);
    assert!(
        mesh.indices
            .iter()
            .all(|index| (*index as usize) < mesh.vertices.len())
    );
    let [statue, lamp] = [mesh.placements[0], mesh.placements[1]];
    assert!((statue.ground - 2.0).abs() < 0.01);
    assert!(
        lamp.ground > 3.0,
        "lamp on the bridge deck: {}",
        lamp.ground
    );
}

#[test]
fn large_floors_are_split_until_they_follow_the_ground() {
    let mut builder = Builder::default();
    let square: Vec<glam::DVec2> = [(0.0, 0.0), (40.0, 0.0), (40.0, 40.0), (0.0, 40.0)]
        .map(|(x, y)| glam::DVec2::new(x, y))
        .to_vec();
    builder.flat(
        &[square],
        7.0,
        &|at| Point::new(at, 0.0, 0.0),
        [0.5; 3],
        PLAIN,
    );
    for triangle in builder.indices.chunks(3) {
        let [a, b, c] = [0, 1, 2].map(|i| {
            let [x, y, _] = builder.vertices[triangle[i] as usize].position;
            glam::Vec2::new(x, y)
        });
        assert!(a.distance(b) <= 7.01 && b.distance(c) <= 7.01 && c.distance(a) <= 7.01);
        assert!((b - a).perp_dot(c - a) > 0.0);
    }
}

#[test]
fn every_kind_of_object_has_a_model() {
    let library = models();
    for (kind, range) in PropKind::ALL.iter().zip(&library.ranges) {
        assert!(!range.is_empty(), "{kind:?}");
    }
    assert!(!library.shelter.is_empty() && !library.light_pool.is_empty());
}

#[test]
fn a_quay_of_the_next_block_also_keeps_the_ground_above_high_tide() {
    let content: DetailTile = serde_json::from_str(
        r#"{"floors":[],"roses":[],"bridges":[],"quays":[],"objects":[{"kind":"lamp","point":[-34.87081,-8.0631]}],
        "nearby_quays":[[[-34.8708,-8.0634],[-34.8708,-8.0628]]]}"#,
    )
    .unwrap();
    let mesh = DetailMesh::build(a_tile(), &content, &|_, _| 0.1);
    assert!((mesh.placements[0].ground - 1.7).abs() < 0.01);
}

#[test]
fn the_ground_stays_above_high_tide_only_beside_the_quay() {
    let content: DetailTile = serde_json::from_str(
        r#"{"floors":[],"roses":[],"bridges":[],"quays":[[[-34.8708,-8.0634],[-34.8708,-8.0628]]],
        "objects":[{"kind":"lamp","point":[-34.87081,-8.0631]},{"kind":"lamp","point":[-34.8718,-8.0631]}]}"#,
    )
    .unwrap();
    let mesh = DetailMesh::build(a_tile(), &content, &|_, _| 0.9);
    let [beside, inland] = [mesh.placements[0], mesh.placements[1]];
    assert!((beside.ground - 1.7).abs() < 0.01, "{}", beside.ground);
    assert!((inland.ground - 0.9).abs() < 0.01, "{}", inland.ground);
}

#[test]
fn a_square_has_its_floors_kerbs_and_fence() {
    const SQUARE: &[u8] = br#"{"floors":[{"kind":"lawn","rings":[[[-34.8714,-8.0634],[-34.8712,-8.0634],[-34.8712,-8.0632]]]},
{"kind":"water","rings":[[[-34.8711,-8.0631],[-34.871,-8.0631],[-34.871,-8.063]]]}],"quays":[],"roses":[],"bridges":[],"objects":[],
"edges":[{"kind":"kerb","line":[[-34.8714,-8.0634],[-34.8713,-8.0634]]},{"kind":"fence","line":[[-34.8712,-8.0634],[-34.8712,-8.0633]]}]}"#;
    let content: DetailTile = serde_json::from_slice(SQUARE).unwrap();
    let without_edges = DetailTile {
        edges: Vec::new(),
        ..content.clone()
    };
    let height = |tile: &DetailTile| DetailMesh::build(a_tile(), tile, &|_, _| 2.0);
    let (bare, edged) = (height(&without_edges), height(&content));
    assert!(!bare.indices.is_empty());
    assert!(edged.indices.len() > bare.indices.len() + 500);
}

#[test]
fn a_crossing_is_painted_and_wires_hang_between_posts() {
    let content: DetailTile = serde_json::from_str(
        r#"{"floors":[],"roses":[],"bridges":[],"quays":[],"objects":[],
        "crossings":[{"point":[-34.871,-8.063],"heading":90.0,"width_m":8.0,"length_m":3.0,"order":11,"stop":"both","patch_m":[-3.5,3.5]}],
        "wires":[[[-34.8712,-8.063],[-34.8709,-8.063]]]}"#,
    )
    .unwrap();
    let mesh = DetailMesh::build(a_tile(), &content, &|_, _| 2.0);
    assert!(mesh.upright_from > 60);
    assert_eq!(mesh.indices.len() as u32, mesh.upright_from);
    assert_eq!(mesh.wires.len(), 3 * 8 * 6);
    let lowest = mesh
        .wires
        .iter()
        .take(8 * 6)
        .map(|vertex| vertex.position[2])
        .fold(f32::MAX, f32::min);
    assert!(lowest < 6.5 && lowest > 5.8, "sag: {lowest}");
}

#[test]
fn old_centre_pavements_stack_above_the_floors_they_replace() {
    let kinds: Vec<FloorKind> =
        serde_json::from_str(r#"["sett","rail","portuguese","portuguese_plain"]"#).unwrap();
    let [sett, rail, drawn, plain] = [kinds[0], kinds[1], kinds[2], kinds[3]];
    assert!(floors::lift(rail, 6) > floors::lift(sett, 6));
    assert!(floors::lift(drawn, 0) > floors::lift(FloorKind::Plaza, 0));
    assert_eq!(floors::lift(drawn, 0), floors::lift(plain, 0));
}

#[test]
fn a_ropeway_stands_on_a_mast_and_stretches_its_two_cables() {
    let content: DetailTile = serde_json::from_str(
        r#"{"floors":[],"roses":[],"bridges":[],"quays":[],"objects":[],
        "ropeways":[{"line":[[-34.8712,-8.063],[-34.8690,-8.063]],"heights_m":[14.0,6.0]}]}"#,
    )
    .unwrap();
    let mesh = DetailMesh::build(a_tile(), &content, &|_, _| 2.0);
    assert!(!mesh.indices.is_empty());
    assert_eq!(mesh.wires.len(), 2 * 8 * 6);
    assert!((mesh.wires[0].ground - 16.0).abs() < 0.01);
}

#[test]
fn terraces_climb_one_rise_at_a_time_from_their_front() {
    let content: DetailTile = serde_json::from_str(
        r#"{"floors":[],"roses":[],"bridges":[],"quays":[],"objects":[],
        "terraces":[{"corners":[[-34.8712,-8.063],[-34.871,-8.063],[-34.871,-8.0628],[-34.8712,-8.0628]],
        "steps":4,"rise_m":0.3}]}"#,
    )
    .unwrap();
    let mesh = DetailMesh::build(a_tile(), &content, &|_, _| 2.0);
    let top = mesh
        .vertices
        .iter()
        .map(|vertex| vertex.position[2])
        .fold(f32::MIN, f32::max);
    assert!((top - 1.65).abs() < 0.05, "{top}");
}
