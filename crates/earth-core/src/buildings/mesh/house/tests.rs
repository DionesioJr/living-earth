use glam::DVec3;

use super::*;
use crate::buildings::{BuildingDetail, BuildingMesh};
use crate::collision::{Sheet, Shown, World};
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

fn house(id: u32, height: f64) -> Building {
    Building {
        id: format!("house-{id}"),
        estimated_height_m: Some(height),
        front: Some(180),
        crowding: 2,
        rings: vec![vec![
            degrees(0.0, 0.0),
            degrees(8.0, 0.0),
            degrees(8.0, 14.0),
            degrees(0.0, 14.0),
        ]],
        ..Building::default()
    }
}

fn tile() -> TileId {
    TileId::containing(14, LATITUDE, LONGITUDE)
}

fn mesh(building: &Building, detail: BuildingDetail) -> BuildingMesh {
    BuildingMesh::build(
        tile(),
        std::slice::from_ref(building),
        detail,
        &StyleBook::default(),
        |_, _| 0.0,
    )
}

#[test]
fn a_house_is_always_the_same_and_its_neighbours_differ() {
    let shapes: Vec<(usize, Vec<[u8; 4]>)> = (0..40)
        .map(|id| {
            let built = mesh(&house(id, 3.2), BuildingDetail::FULL);
            let again = mesh(&house(id, 3.2), BuildingDetail::FULL);
            assert_eq!(built.indices, again.indices);
            (
                built.indices.len(),
                built.vertices.iter().map(|v| v.color).collect(),
            )
        })
        .collect();
    let mut different = shapes.clone();
    different.sort();
    different.dedup();
    assert!(different.len() > 20, "{}", different.len());
}

#[test]
fn every_triangle_faces_its_normal_and_stays_near_the_footprint() {
    for id in 0..120 {
        let mut building = house(id, if id % 3 == 0 { 6.0 } else { 3.2 });
        building.main_street = id % 7 == 0;
        let built = mesh(&building, BuildingDetail::FULL);
        let position = |index: u32| {
            let [x, y, z] = built.vertices[index as usize].position.map(f64::from);
            DVec3::new(x, y, z) / f64::from(i16::MAX) * built.reach
        };
        for triangle in built.indices.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(position);
            let normal = built.vertices[triangle[0] as usize].normal.map(f64::from);
            let facing = (b - a).cross(c - a);
            assert!(
                facing.length() < 0.05 || facing.dot(DVec3::from_array(normal)) > 0.0,
                "{id}"
            );
        }
        let heights = (0..built.vertices.len() as u32).map(|index| position(index).z);
        assert!(heights.fold(0.0, f64::max) < 9.5, "{id}");
    }
}

#[test]
fn the_far_house_keeps_no_yard_and_costs_little() {
    let far = BuildingDetail {
        has_yards: false,
        has_ornaments: false,
        ..BuildingDetail::FULL
    };
    for id in 0..40 {
        let near = mesh(&house(id, 3.2), BuildingDetail::FULL);
        let distant = mesh(&house(id, 3.2), far);
        assert!(distant.vertices.len() <= 40, "{}", distant.vertices.len());
        assert!(near.vertices.len() < 260, "{}", near.vertices.len());
    }
}

#[test]
fn walkers_meet_the_front_wall_and_never_get_behind_it() {
    for id in 0..60 {
        let building = house(id, 3.2);
        let mut sheet = Sheet::new(tile());
        sheet.add_buildings(
            tile(),
            std::slice::from_ref(&building),
            &StyleBook::default(),
            |_, _| 0.0,
        );
        let world = World::new(
            LATITUDE,
            LONGITUDE,
            [std::sync::Arc::new(sheet)],
            Shown::ALL,
            1.0,
        );
        let at = |x: f64, y: f64| {
            let [longitude, latitude] = degrees(x, y);
            world.local(latitude, longitude, 0.0).truncate()
        };
        for depth in [0.5, 1.5, 9.0] {
            assert!(
                world.is_inside_building(at(4.0, depth), 1.0, 2.0),
                "{id} {depth}"
            );
        }
        assert!(!world.is_inside_building(at(4.0, -1.0), 0.5, 1.5), "{id}");
    }
}
