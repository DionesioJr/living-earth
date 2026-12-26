use super::*;
use crate::data_file::tests::{Folder, deflate};

fn tile() -> TileId {
    TileId::containing(14, -8.0692, -34.8853)
}

fn spot(east_degrees: f64, lift: f64) -> Spot {
    let bounds = tile().bounds();
    [
        bounds.longitude(0.5) + east_degrees,
        bounds.latitude(0.5),
        lift,
        -1.0,
        0.0,
    ]
}

fn line(bed: Bed, lift: f64) -> RailwayTile {
    RailwayTile {
        tracks: vec![Track {
            kind: TrackKind::Subway,
            gauge: 1.6,
            power: Some(Power::Wire),
            bed,
            points: vec![spot(0.0, lift), spot(0.0005, lift)],
        }],
        ..RailwayTile::default()
    }
}

fn mesh(content: RailwayTile, detail: RailwayDetail) -> RailwayMesh {
    RailwayMesh::build(tile(), &[content], detail, &|_, _| 4.0)
}

#[test]
fn only_the_near_mesh_carries_sleepers_rails_and_wires() {
    let near = mesh(line(Bed::Ballast, 0.0), RailwayDetail::Near);
    let far = mesh(line(Bed::Ballast, 0.0), RailwayDetail::Far);
    assert!(far.indices.len() * 10 < near.indices.len());
    assert!(near.vertices.iter().any(|vertex| vertex.normal[3] == 1));
    assert!(near.vertices.iter().any(|vertex| vertex.normal[3] == 2));
    assert!(far.vertices.iter().all(|vertex| vertex.normal[3] == 0));
    let gauge = near
        .vertices
        .iter()
        .filter(|vertex| vertex.color[3] == builder::STEEL && vertex.position[1].abs() < 0.84)
        .map(|vertex| vertex.position[1].abs())
        .fold(f32::MAX, f32::min);
    assert!((gauge - 0.8).abs() < 0.02, "{gauge}");
}

#[test]
fn the_street_stays_clear_at_a_level_crossing() {
    let crossing = mesh(line(Bed::Crossing, 0.0), RailwayDetail::Near);
    let materials = crossing.vertices.iter().map(|vertex| vertex.color[3]);
    assert!(materials.clone().any(|material| material == builder::STEEL));
    assert!(
        materials
            .into_iter()
            .all(|material| material != builder::GRAVEL && material != builder::SLEEPER)
    );
}

#[test]
fn a_deck_has_thickness_above_the_ground() {
    let deck = mesh(line(Bed::Deck, 5.5), RailwayDetail::Far);
    let heights = || deck.vertices.iter().map(|vertex| vertex.position[2]);
    let lowest = heights().fold(f32::MAX, f32::min);
    let highest = heights().fold(f32::MIN, f32::max);
    assert!(lowest > 3.0 && highest - lowest > 1.5, "{lowest} {highest}");
}

#[test]
fn reads_a_published_tile_and_the_replaced_buildings() {
    let folder = Folder::new();
    let bounds = r#"[-35.4,-8.6,-34.7,-7.5]"#;
    let metadata = format!(
        r#"{{"attribution":"OSM","level":14,"encoding":"zlib-json","bounds":{bounds},"replaced_buildings":["a"]}}"#
    );
    folder.write("recife/railways/metadata.json", metadata.as_bytes());
    let content = r#"{"spans":[],"tracks":[{"kind":"light_rail","gauge":1.0,"power":null,"bed":"ballast","points":[[-34.88,-8.07,0.0,-1,0.0]]}]}"#;
    let id = tile();
    folder.write(
        &format!("recife/railways/{}/{}.bin", id.x, id.y),
        &deflate(content.as_bytes()),
    );
    let store = RailwayStore::open(&folder.0).unwrap();
    assert!(store.covers(id));
    assert_eq!(
        store.load(id).unwrap()[0].tracks[0].kind,
        TrackKind::LightRail
    );
    assert_eq!(
        store.replaced_with(&HashSet::from(["b".to_owned()])).len(),
        2
    );
}
