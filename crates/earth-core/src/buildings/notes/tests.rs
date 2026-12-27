use glam::DVec3;

use super::super::{BuildingDetail, BuildingMesh, BuildingStore, Facade, FacadeKind};
use super::*;
use crate::data_file::tests::{Folder, real_data};
use crate::tile::TileId;

const NOTES: &str = r##"{"attribution":"fotos","styles":{"palace":{"wall":"#E3C679","trim":"#F1E9D0",
    "frame":"#E6E2D6","plinth":"#56545A","rail":"#303030","bay_m":2.5,"parapet_m":1.0,"cornices":true,
    "floors":[{"height_m":5.0,"opening":"arch","fill":"door","width_m":1.4,"top_m":4.0},
              {"height_m":4.0,"opening":"rect","width_m":1.2,"sill_m":0.1,"top_m":3.2,"balcony":"each"}]}},
    "buildings":{"skyscraper":{"is_modern":true},"tower":{"style":"palace","has_merlons":true,
        "pediments":[{"toward":180,"width_m":6,"rise_m":1.5,"is_curved":true,"finial_m":1.5}],
        "clocks":[{"toward":180,"height_m":6,"radius_m":0.8}],
        "fronts":[{"toward":90,"spread":60,"style":"palace"}]},
      "dome":{"style":"palace","height_m":16,"from_m":10,
        "dome":{"shape":"pointed","color":"#777777","drum":"#DDDDCC","radius_m":2,"finial_m":2,"is_open":true}}}}"##;

fn block(id: &str, side: f64) -> Building {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "kind": "office",
        "height": 24.0,
        "rings": [[[-34.9, -8.12], [-34.9 + side, -8.12], [-34.9 + side, -8.12 + side], [-34.9, -8.12 + side]]],
    }))
    .unwrap()
}

fn notes() -> Notes {
    let folder = Folder::new();
    folder.write("recife/buildings_of_note/notes.json", NOTES.as_bytes());
    Notes::open(&folder.0).unwrap()
}

#[test]
fn a_preserved_building_never_gets_a_modern_facade_on_its_own() {
    let mut building = block("x", 0.0002);
    assert_ne!(Facade::of(&building, 480.0).kind, FacadeKind::Described);
    building.is_historic = true;
    for (height, footprint) in [(24.0, 480.0), (12.0, 2_000.0), (45.0, 900.0), (4.0, 80.0)] {
        building.source_height_m = Some(height);
        for tag in [None, Some("office"), Some("apartments"), Some("warehouse")] {
            building.kind = tag.map(str::to_owned);
            assert_eq!(Facade::of(&building, footprint).kind, FacadeKind::Described);
        }
    }
}

#[test]
fn noted_buildings_take_their_style_height_and_wall_colour() {
    let notes = notes();
    let mut buildings = [
        block("tower", 0.0002),
        block("dome", 0.00004),
        block("other", 0.0002),
    ];
    notes.apply(&mut buildings);
    assert!(buildings[0].is_historic && buildings[2].design.is_none());
    assert_eq!(buildings[1].source_height_m, Some(16.0));
    let style = Facade::of(&buildings[0], 480.0).style;
    assert_eq!(notes.styles.get(style).floors.len(), 2);
    assert_eq!(buildings[0].facade, Some(SurfaceColor([227, 198, 121])));
    assert_eq!(notes.attributions().collect::<Vec<_>>(), ["fotos"]);
}

#[test]
fn a_source_can_say_that_a_preserved_building_is_modern() {
    let mut buildings = [block("skyscraper", 0.0002)];
    buildings[0].is_historic = true;
    notes().apply(&mut buildings);
    assert_ne!(Facade::of(&buildings[0], 480.0).kind, FacadeKind::Described);
}

#[test]
fn unknown_styles_are_reported() {
    let folder = Folder::new();
    folder.write(
        "recife/buildings_of_note/notes.json",
        br#"{"attribution":"a","styles":{},"buildings":{"x":{"style":"nada"}}}"#,
    );
    assert!(matches!(
        Notes::open(&folder.0),
        Err(DataError::InvalidContent { .. })
    ));
}

#[test]
fn shaped_details_face_outwards_and_only_appear_up_close() {
    let notes = notes();
    let mut buildings = [block("tower", 0.0002), block("dome", 0.00004)];
    notes.apply(&mut buildings);
    let tile = TileId::containing(14, -8.1199, -34.8999);
    let far = BuildingDetail {
        has_ornaments: false,
        has_yards: false,
        has_far_walls: false,
        is_solid: false,
        ..BuildingDetail::FULL
    };
    let [near, distant] = [BuildingDetail::FULL, far]
        .map(|detail| BuildingMesh::build(tile, &buildings, detail, &notes.styles, |_, _| 0.0));
    assert!(near.indices.len() > distant.indices.len() * 3);
    assert!(near.indices.len() < 30_000, "{}", near.indices.len());
    let position = |index: u32| {
        let [x, y, z] = near.vertices[index as usize].position.map(f64::from);
        DVec3::new(x, y, z) / f64::from(i16::MAX) * near.reach
    };
    for triangle in near.indices.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(position);
        let normal = near.vertices[triangle[0] as usize].normal.map(f64::from);
        let facing = (b - a).cross(c - a);
        assert!(facing.length() < 0.05 || facing.dot(DVec3::from_array(normal)) > 0.0);
    }
}

#[test]
#[ignore = "precisa da pasta data, indicada em EARTH_DATA, com a tabela gerada"]
fn real_marco_zero_palaces_are_described() {
    let regions = real_data().join("regions");
    let notes = std::env::var_os("EARTH_BUILDINGS_OF_NOTE").map_or_else(
        || regions.clone(),
        |data| std::path::PathBuf::from(data).join("regions"),
    );
    let store = BuildingStore::open(&regions)
        .unwrap()
        .with_notes(Notes::open(&notes).unwrap());
    let content = store
        .load(TileId::containing(14, -8.0627, -34.8713))
        .unwrap();
    let described = content
        .buildings
        .iter()
        .filter(|building| building.design.is_some())
        .count();
    assert!(described > 30, "{described}");
}

#[test]
fn a_noted_tower_rises_above_the_roof_with_its_dome() {
    let folder = Folder::new();
    let content = NOTES.replace(
        r#""has_merlons":true,"#,
        r##""towers":[{"toward":180,"width_m":5,"height_m":32,"style":"palace",
            "dome":{"shape":"bell","color":"#404040","drum":"#DDDDCC","radius_m":2,"finial_m":3}}],"##,
    );
    folder.write("recife/buildings_of_note/notes.json", content.as_bytes());
    let notes = Notes::open(&folder.0).unwrap();
    let mut buildings = [block("tower", 0.0002)];
    let highest = |buildings: &[Building]| {
        let tile = TileId::containing(14, -8.12, -34.9);
        let detail = BuildingDetail::FULL;
        let mesh = BuildingMesh::build(tile, buildings, detail, &notes.styles, |_, _| 0.0);
        let top = mesh.vertices.iter().map(|vertex| vertex.above_ground).max();
        f64::from(top.unwrap()) / f64::from(i16::MAX) * mesh.reach.z
    };
    notes.apply(&mut buildings);
    let with_tower = highest(&buildings);
    assert!(with_tower > 35.0 && with_tower < 40.0, "{with_tower}");
    assert_eq!(buildings[0].design.as_ref().unwrap().towers.len(), 1);
}
