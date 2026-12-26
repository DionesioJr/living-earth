use std::sync::Arc;

use glam::DVec2;

use super::*;
use crate::buildings::{BuildingDetail, BuildingMesh, BuildingStore, Lot};
use crate::collision::{Footing, Sheet, Shown, World};
use crate::tile::TileId;

const LATITUDE: f64 = -7.89;
const LONGITUDE: f64 = -34.91;
const METRES_PER_DEGREE: f64 = 111_195.0;

fn degrees(x: f64, y: f64) -> [f64; 2] {
    [
        LONGITUDE + x / (METRES_PER_DEGREE * LATITUDE.to_radians().cos()),
        LATITUDE + y / METRES_PER_DEGREE,
    ]
}

fn walled_house() -> Building {
    Building {
        id: "walled".to_owned(),
        estimated_height_m: Some(3.0),
        front: Some(180),
        crowding: 2,
        rings: vec![vec![
            degrees(0.0, 5.0),
            degrees(8.0, 5.0),
            degrees(8.0, 14.0),
            degrees(0.0, 14.0),
        ]],
        lots: vec![Lot {
            kind: LotKind::Popular,
            points: vec![
                degrees(-2.0, 0.0),
                degrees(10.0, 0.0),
                degrees(10.0, 18.0),
                degrees(-2.0, 18.0),
            ],
            edges: vec![LotEdge::Front, LotEdge::Wall, LotEdge::Wall, LotEdge::Wall],
        }],
        ..Building::default()
    }
}

fn world(building: &Building) -> World {
    let tile = TileId::containing(14, LATITUDE, LONGITUDE);
    let mut sheet = Sheet::new(tile);
    sheet.add_buildings(
        tile,
        std::slice::from_ref(building),
        &StyleBook::default(),
        |_, _| 0.0,
    );
    World::new(LATITUDE, LONGITUDE, [Arc::new(sheet)], Shown::ALL, 1.0)
}

#[test]
fn gates_leave_wall_on_both_sides_and_never_overlap() {
    let found = spans(10.0, &[(2.0, 1.1), (7.0, 2.8)]);
    assert_eq!(found.iter().filter(|span| span.is_gate).count(), 2);
    assert!((found.iter().map(|span| span.to - span.from).sum::<f64>() - 10.0).abs() < 1e-9);
    for pair in found.windows(2) {
        assert!((pair[0].to - pair[1].from).abs() < 1e-9);
    }
    let gates = |found: Vec<Span>| found.iter().filter(|span| span.is_gate).count();
    assert_eq!(gates(spans(10.0, &[(4.0, 1.1), (4.2, 2.8)])), 1);
    assert_eq!(gates(spans(1.0, &[(0.5, 1.1)])), 0);
}

#[test]
fn walls_stop_the_walker_and_the_open_gate_lets_it_in() {
    let world = world(&walled_house());
    let at = |x: f64, y: f64| {
        let [longitude, latitude] = degrees(x, y);
        world.local(latitude, longitude, 0.0).truncate()
    };
    let reaches = |from: DVec2, to: DVec2| {
        let mut footing = Footing {
            at: from,
            feet: 0.0,
        };
        for _ in 0..200 {
            let step = (to - footing.at).clamp_length_max(0.1);
            footing = world.walk(footing, footing.at + step, 0.3, &|_| 0.0);
        }
        footing.at.distance(to) < 0.3
    };
    let crossings = (0..24)
        .map(|step| -1.5 + 0.5 * f64::from(step))
        .filter(|&x| reaches(at(x, -2.0), at(x, 2.5)))
        .count();
    assert!(crossings >= 1, "the gate is closed");
    assert!(
        crossings <= 10,
        "the front wall does not block: {crossings}"
    );
    assert!(
        !reaches(at(-5.0, 9.0), at(-1.0, 9.0)),
        "the side wall is open"
    );
}

#[test]
fn a_lot_is_the_same_every_time_and_far_walls_cost_less() {
    let building = walled_house();
    let build = |detail| {
        BuildingMesh::build(
            TileId::containing(14, LATITUDE, LONGITUDE),
            std::slice::from_ref(&building),
            detail,
            &StyleBook::default(),
            |_, _| 0.0,
        )
    };
    let near = build(BuildingDetail::FULL);
    assert_eq!(near.indices, build(BuildingDetail::FULL).indices);
    let far = BuildingDetail {
        has_yards: false,
        has_far_walls: true,
        ..BuildingDetail::FULL
    };
    let bare = BuildingDetail {
        has_far_walls: false,
        ..far
    };
    let added = build(far).indices.len() - build(bare).indices.len();
    assert_eq!(added, 6);
}

#[test]
#[ignore = "precisa da pasta data em EARTH_DATA, com os lotes nela ou em EARTH_LOTS"]
fn real_lots_keep_the_triangles_within_a_quarter_more() {
    let data = std::path::PathBuf::from(std::env::var("EARTH_DATA").expect("EARTH_DATA"));
    let lots =
        std::env::var_os("EARTH_LOTS").map_or_else(|| data.clone(), std::path::PathBuf::from);
    let store = BuildingStore::open(&data.join("regions"))
        .unwrap()
        .with_lots(&lots.join("regions"))
        .unwrap();
    let places = [
        (-7.89, -34.91),
        (-8.0245, -34.9135),
        (-8.12, -34.945),
        (-8.061, -34.89),
        (-8.051, -34.93),
    ];
    let near = BuildingDetail::FULL;
    let far = BuildingDetail {
        has_yards: false,
        has_far_walls: true,
        ..BuildingDetail::FULL
    };
    for (latitude, longitude) in places {
        let tile = TileId::containing(14, latitude, longitude);
        let content = store.load(tile).unwrap();
        let mut bare = content.buildings.clone();
        bare.iter_mut().for_each(|building| building.lots.clear());
        assert!(content.buildings.iter().any(|b| !b.lots.is_empty()));
        for (name, detail, most) in [("near", near, 1.6), ("far", far, 1.25)] {
            let count = |buildings: &[Building]| {
                BuildingMesh::build(tile, buildings, detail, store.style_book(), |_, _| 0.0)
                    .indices
                    .len()
                    / 3
            };
            let (with, without) = (count(&content.buildings), count(&bare));
            let ratio = with as f64 / without as f64;
            assert!(
                ratio <= most,
                "{name} {latitude} {longitude}: {ratio} {with} {without}"
            );
        }
    }
}

#[test]
fn walls_and_stairs_stay_out_of_the_near_relief() {
    let tile = TileId::containing(14, LATITUDE, LONGITUDE);
    let count = |building: &Building| {
        let mesh = BuildingMesh::build(
            tile,
            std::slice::from_ref(building),
            BuildingDetail::FULL,
            &StyleBook::default(),
            |_, _| 0.0,
        );
        let relief = crate::buildings::WallSet::of(&mesh);
        (relief.walls.len(), relief.roofs.len())
    };
    let fenced = walled_house();
    let mut open = fenced.clone();
    open.lots[0].edges = vec![LotEdge::Open; 4];
    assert_eq!(count(&fenced), count(&open));
}
