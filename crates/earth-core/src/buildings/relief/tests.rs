use std::sync::Arc;

use glam::{DVec3, Vec3};

use super::walls::chance;
use super::*;
use crate::buildings::{Building, BuildingDetail, BuildingMesh, StyleBook};
use crate::geodesy::Geodetic;
use crate::tile::TileId;

const LATITUDE: f64 = -8.12;
const LONGITUDE: f64 = -34.9;
const METRES_PER_DEGREE: f64 = 111_195.0;

fn block(id: u32, kind: &str, height: f64, east: f64) -> Building {
    let degrees = |x: f64, y: f64| {
        [
            LONGITUDE + (east + x) / (METRES_PER_DEGREE * LATITUDE.to_radians().cos()),
            LATITUDE + y / METRES_PER_DEGREE,
        ]
    };
    Building {
        id: format!("{kind}-{id}"),
        kind: Some(kind.to_owned()),
        estimated_height_m: Some(height),
        front: Some(180),
        rings: vec![vec![
            degrees(0.0, 0.0),
            degrees(18.0, 0.0),
            degrees(18.0, 14.0),
            degrees(0.0, 14.0),
        ]],
        ..Building::default()
    }
}

fn town() -> Vec<Building> {
    [
        ("apartments", 45.0),
        ("office", 40.0),
        ("yes", 12.0),
        ("warehouse", 8.0),
        ("house", 3.2),
        ("yes", 6.0),
    ]
    .iter()
    .enumerate()
    .map(|(index, (kind, height))| block(index as u32, kind, *height, index as f64 * 25.0))
    .collect()
}

fn walls() -> (BuildingMesh, Arc<WallSet>) {
    let mesh = BuildingMesh::build(
        TileId::containing(14, LATITUDE, LONGITUDE),
        &town(),
        BuildingDetail::FULL,
        &StyleBook::default(),
        |_, _| 0.0,
    );
    let walls = Arc::new(WallSet::of(&mesh));
    (mesh, walls)
}

fn street() -> DVec3 {
    Geodetic::new(LATITUDE - 12.0 / METRES_PER_DEGREE, LONGITUDE, 2.0).to_ecef()
}

fn built(limits: ReliefLimits) -> ReliefMesh {
    ReliefMesh::build(&[walls().1], &StyleBook::default(), street(), limits)
}

fn wide() -> ReliefLimits {
    ReliefLimits {
        reach_m: 300.0,
        triangles: 1_000_000,
    }
}

#[test]
fn every_painted_wall_of_the_flat_mesh_is_found() {
    let (mesh, set) = walls();
    let painted = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|triangle| {
            let vertex = &mesh.vertices[triangle[0] as usize];
            vertex.facade[3] & 7 > 0 && vertex.facade[1] > 0 && vertex.normal[2] == 0
        })
        .count();
    let triangles: usize = set
        .walls
        .iter()
        .map(|wall| if wall.is_gable { 1 } else { 2 })
        .sum();
    assert_eq!(triangles, painted);
}

#[test]
fn walls_get_openings_with_depth_and_things_that_stand_out() {
    let mesh = built(wide());
    assert_eq!(mesh.walls, walls().1.walls.len());
    assert!(mesh.vertices.iter().any(|vertex| vertex.depth > 0.5));
    assert!(mesh.vertices.iter().any(|vertex| vertex.depth < -0.4));
    assert!(!mesh.casting_indices.is_empty() && !mesh.indices.is_empty());
    let protrusion = mesh
        .vertices
        .iter()
        .map(|vertex| -vertex.depth)
        .fold(0.0, f32::max);
    assert!(protrusion <= 1.2, "{protrusion}");
}

#[test]
fn every_triangle_faces_its_normal() {
    let mesh = built(wide());
    for triangle in mesh
        .indices
        .iter()
        .chain(&mesh.casting_indices)
        .copied()
        .collect::<Vec<u32>>()
        .as_chunks::<3>()
        .0
    {
        let [a, b, c] = triangle.map(|index| Vec3::from(mesh.vertices[index as usize].position));
        let normal = mesh.vertices[triangle[0] as usize].normal;
        let normal = Vec3::new(
            f32::from(normal[0]),
            f32::from(normal[1]),
            f32::from(normal[2]),
        );
        let turn = (b - a).cross(c - a);
        assert!(turn.length() < 0.02 || turn.dot(normal) > 0.0);
    }
}

#[test]
fn the_triangle_budget_shortens_the_reach_and_keeps_the_nearest() {
    let all = built(wide());
    let tight = built(ReliefLimits {
        triangles: 9_000,
        ..wide()
    });
    assert!(tight.walls < all.walls);
    assert!(tight.reach_m < all.reach_m);
    assert!(tight.triangles() < all.triangles());
    assert!(tight.triangles() <= 9_000, "{}", tight.triangles());
}

#[test]
fn the_same_buildings_always_give_the_same_depth() {
    let [first, second] = [built(wide()), built(wide())];
    assert_eq!(first.indices, second.indices);
    assert_eq!(first.vertices.len(), second.vertices.len());
    assert!((0.0..=1.0).contains(&chance(7, 9)));
}
