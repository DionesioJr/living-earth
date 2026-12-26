use glam::{DVec2, DVec3};

use super::outline::{enclosing_rectangle, simplified};
use super::*;
use crate::data_file::tests::{Folder, deflate, real_data};
use crate::tile::TileId;

const COURTYARD: &str = r#"{"buildings":[{"id":"a","name":null,"kind":null,"height":20.0,"height_source":"measured","floors":null,"min_height":null,
    "rings":[[[-34.9,-8.12],[-34.8996,-8.12],[-34.8996,-8.1196],[-34.9,-8.1196],[-34.9,-8.12]],
             [[-34.8999,-8.1199],[-34.8999,-8.1197],[-34.8997,-8.1197],[-34.8997,-8.1199],[-34.8999,-8.1199]]]}]}"#;

fn courtyard() -> (TileId, BuildingTile) {
    (
        TileId::containing(14, -8.1198, -34.8998),
        serde_json::from_str(COURTYARD).unwrap(),
    )
}

fn position(mesh: &BuildingMesh, index: u32) -> DVec3 {
    let [x, y, z] = mesh.vertices[index as usize].position.map(f64::from);
    DVec3::new(x, y, z) / f64::from(i16::MAX) * mesh.reach
}

#[test]
fn triangles_face_the_same_way_as_their_normals() {
    let (tile, content) = courtyard();
    let mesh = BuildingMesh::build(
        tile,
        &content.buildings,
        BuildingDetail::FULL,
        &StyleBook::default(),
        |_, _| 5.0,
    );
    let mut roof_area = 0.0;
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(|index| position(&mesh, index));
        let normal = mesh.vertices[triangle[0] as usize].normal.map(f64::from);
        let facing = (b - a).cross(c - a);
        assert!(facing.dot(DVec3::from_array(normal)) > 0.0);
        if normal[2] > 0.0 {
            roof_area += facing.length() / 2.0;
        }
    }
    let expected = 44.07 * 44.23 * 0.75;
    assert!((roof_area - expected).abs() < 15.0, "{roof_area}");
}

#[test]
fn stands_on_the_ground_with_the_height_from_the_source() {
    let (tile, content) = courtyard();
    let mesh = BuildingMesh::build(
        tile,
        &content.buildings,
        BuildingDetail::FULL,
        &StyleBook::default(),
        |_, _| 5.0,
    );
    let heights: Vec<f64> = (0..mesh.vertices.len() as u32)
        .map(|index| position(&mesh, index).z)
        .collect();
    let highest = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let lowest = heights.iter().copied().fold(f64::INFINITY, f64::min);
    assert!((highest - 25.0).abs() < 0.01);
    assert!((lowest - (5.0 - FOUNDATION_M)).abs() < 0.01);
    assert!(mesh.vertices.iter().all(|v| v.has_known_height == i8::MAX));
}

#[test]
fn unknown_heights_are_marked_and_small_buildings_can_be_skipped() {
    let (tile, mut content) = courtyard();
    content.buildings[0].source_height_m = None;
    let mesh = BuildingMesh::build(
        tile,
        &content.buildings,
        BuildingDetail::FULL,
        &StyleBook::default(),
        |_, _| 0.0,
    );
    assert!(mesh.vertices.iter().all(|v| v.has_known_height == 0));
    let only_large = BuildingDetail {
        smallest_box_m: 25.0,
        smallest_outline_m: 25.0,
        has_ornaments: false,
        has_yards: false,
        has_far_walls: false,
        is_solid: false,
    };
    let distant = BuildingMesh::build(
        tile,
        &content.buildings,
        only_large,
        &StyleBook::default(),
        |_, _| 0.0,
    );
    assert!(distant.indices.is_empty());
}

#[test]
fn distant_buildings_become_a_box_in_the_same_direction() {
    let turn = DVec2::from_angle(0.4);
    let l_shape = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 5.0),
        (8.0, 5.0),
        (8.0, 10.0),
        (0.0, 10.0),
    ];
    let outline = l_shape.map(|(x, y)| turn.rotate(DVec2::new(x, y)));
    let corners = enclosing_rectangle(&outline);
    let sides = [
        corners[0].distance(corners[1]),
        corners[1].distance(corners[2]),
    ];
    assert!((sides[0] * sides[1] - 200.0).abs() < 1e-6, "{sides:?}");
    assert!((corners[1] - corners[0]).perp_dot(corners[2] - corners[1]) > 0.0);
    let (tile, content) = courtyard();
    let boxes = BuildingDetail {
        smallest_box_m: 0.0,
        smallest_outline_m: 100.0,
        has_ornaments: false,
        has_yards: false,
        has_far_walls: false,
        is_solid: false,
    };
    let mesh = BuildingMesh::build(
        tile,
        &content.buildings,
        boxes,
        &StyleBook::default(),
        |_, _| 5.0,
    );
    assert_eq!(mesh.indices.len(), 10 * 3);
}

#[test]
fn outlines_lose_only_points_that_do_not_change_the_shape() {
    let ring = [
        (0.0, 0.0),
        (5.0, 0.1),
        (10.0, 0.0),
        (10.0, 5.0),
        (12.0, 8.0),
        (10.0, 10.0),
        (0.0, 10.0),
        (0.0, 4.0),
    ]
    .map(DVec2::from);
    let corners = simplified(&ring);
    let expected = [ring[0], ring[2], ring[3], ring[4], ring[5], ring[6]];
    assert_eq!(corners, expected);
}

#[test]
fn reads_only_the_covered_tiles() {
    let folder = Folder::new();
    let (tile, content) = courtyard();
    folder.write(
        "recife/buildings/metadata.json",
        br#"{"attribution":"a","level":14,"encoding":"zlib-json","bounds":[-35.4,-8.6,-34.7,-7.5]}"#,
    );
    folder.write(
        &format!("recife/buildings/{}/{}.bin", tile.x, tile.y),
        &deflate(COURTYARD.as_bytes()),
    );
    let store = BuildingStore::open(&folder.0).unwrap();
    assert!(store.covers(tile));
    assert!(!store.covers(TileId::containing(14, 0.0, 0.0)));
    assert_eq!(store.load(tile).unwrap(), content);
    let empty = store.load(tile.neighbor(1, 0).unwrap()).unwrap();
    assert_eq!(empty, BuildingTile::default());
}

#[test]
fn colors_are_joined_by_id_and_missing_ones_stay_unmarked() {
    let folder = Folder::new();
    let (tile, _) = courtyard();
    let name = format!("{}/{}.bin", tile.x, tile.y);
    let metadata = br#"{"attribution":"a","level":14,"encoding":"zlib-json","bounds":[-35.4,-8.6,-34.7,-7.5],"image_period":"2025","smallest_roof_m2":150.0}"#;
    folder.write("recife/buildings/metadata.json", metadata);
    folder.write("recife/building_colors/metadata.json", metadata);
    folder.write(
        &format!("recife/buildings/{name}"),
        &deflate(COURTYARD.as_bytes()),
    );
    let store = BuildingStore::open(&folder.0).unwrap();
    assert_eq!(store.load(tile).unwrap().buildings[0].roof, None);
    folder.write(
        &format!("recife/building_colors/{name}"),
        &deflate(br##"{"buildings":[{"id":"a","roof":"#C86432"},{"id":"b","roof":"#000000"}]}"##),
    );
    let buildings = store.load(tile).unwrap().buildings;
    assert_eq!(buildings[0].roof, Some(SurfaceColor([200, 100, 50])));
    assert_eq!(buildings[0].facade, None);
    let boxes = BuildingDetail {
        smallest_box_m: 0.0,
        smallest_outline_m: 100.0,
        has_ornaments: false,
        has_yards: false,
        has_far_walls: false,
        is_solid: false,
    };
    for detail in [BuildingDetail::FULL, boxes] {
        let mesh = BuildingMesh::build(tile, &buildings, detail, &StyleBook::default(), |_, _| 0.0);
        for vertex in &mesh.vertices {
            let is_roof = vertex.normal[2] > 0;
            let expected = if is_roof { [200, 100, 50, 255] } else { [0; 4] };
            assert_eq!(vertex.color, expected);
        }
    }
}

#[test]
fn rejects_malformed_colors() {
    for text in ["C86432", "#C864", "#GGGGGG", "#+12345"] {
        assert!(SurfaceColor::try_from(text.to_owned()).is_err(), "{text}");
    }
    assert_eq!(size_of::<BuildingVertex>(), 24);
}

#[test]
#[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
fn real_boa_viagem_has_tall_buildings() {
    let store = BuildingStore::open(&real_data().join("regions")).unwrap();
    let tile = TileId::containing(14, -8.12, -34.899);
    let content = store.load(tile).unwrap();
    let mesh = BuildingMesh::build(
        tile,
        &content.buildings,
        BuildingDetail::FULL,
        &StyleBook::default(),
        |_, _| 0.0,
    );
    assert!(content.buildings.len() > 500);
    assert!((80.0..200.0).contains(&mesh.reach.z), "{}", mesh.reach.z);
    assert!(mesh.reach.truncate().max_element() < 2_000.0);
}

#[test]
fn facade_follows_height_footprint_and_use_and_never_changes() {
    let (_, content) = courtyard();
    let mut building = content.buildings[0].clone();
    let tower = Facade::of(&building, 300.0);
    assert_eq!(tower.packed(), Facade::of(&building, 300.0).packed());
    assert_eq!(tower.floors, 7);
    building.floors = Some(5);
    assert_eq!(Facade::of(&building, 300.0).floors, 5);
    building.source_height_m = Some(5.0);
    assert_eq!(Facade::of(&building, 120.0).kind, FacadeKind::House);
    assert_eq!(Facade::of(&building, 2_000.0).kind, FacadeKind::Shed);
    building.kind = Some("warehouse".to_owned());
    assert_eq!(Facade::of(&building, 120.0).kind, FacadeKind::Shed);
    building.source_height_m = None;
    assert_eq!(Facade::of(&building, 120.0).kind, FacadeKind::Plain);
}

#[test]
fn old_houses_get_clay_roofs_and_their_own_windows() {
    let content: BuildingTile = serde_json::from_str(
        r#"{"buildings":[{"id":"b","kind":null,"height":7.0,"floors":null,"min_height":null,
            "rings":[[[-34.9,-8.12],[-34.89995,-8.12],[-34.89995,-8.1198],[-34.9,-8.1198]]]}]}"#,
    )
    .unwrap();
    let mut content = content;
    content.buildings[0].kind = Some("school".to_owned());
    let tile = TileId::containing(14, -8.1199, -34.89998);
    let mut old = content.buildings.clone();
    old[0].is_historic = true;
    let [plain, historic] = [&content.buildings, &old].map(|buildings| {
        BuildingMesh::build(
            tile,
            buildings,
            BuildingDetail::FULL,
            &StyleBook::default(),
            |_, _| 0.0,
        )
    });
    let highest = |mesh: &BuildingMesh| {
        (0..mesh.vertices.len() as u32)
            .map(|index| position(mesh, index).z)
            .fold(f64::NEG_INFINITY, f64::max)
    };
    assert!(highest(&historic) > highest(&plain) + 1.0);
    for triangle in historic.indices.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(|index| position(&historic, index));
        let normal = historic.vertices[triangle[0] as usize]
            .normal
            .map(f64::from);
        assert!((b - a).cross(c - a).dot(DVec3::from_array(normal)) > 0.0);
    }
    assert_eq!(Facade::of(&old[0], 110.0).kind, FacadeKind::Described);
    assert_ne!(
        Facade::of(&content.buildings[0], 110.0).kind,
        FacadeKind::Described
    );
}

#[test]
fn last_style_survives_packing_and_the_styles_fit_a_uniform_buffer() {
    let (_, content) = courtyard();
    let mut facade = Facade::of(&content.buildings[0], 300.0);
    facade.kind = FacadeKind::Described;
    facade.style = MOST_STYLES as u16 - 1;
    facade.seed = u32::MAX;
    assert_eq!(facade.packed() & 7, FacadeKind::Described as u16);
    assert_eq!((facade.packed() >> 3) & 127, facade.style);
    assert!(MOST_STYLES * size_of::<StyleRecord>() <= 65_536);
}
