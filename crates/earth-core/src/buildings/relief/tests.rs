use std::sync::Arc;

use glam::{DVec3, Vec3};

use super::plan::{AIR_UNIT, SOLAR, TILES};
use super::surfaces::Covering;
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

#[test]
fn flat_roofs_are_found_with_their_building_and_get_equipment() {
    let (_, set) = walls();
    assert!(set.roofs.iter().any(|roof| roof.covering == Covering::Flat));
    let tower = set
        .roofs
        .iter()
        .filter_map(|roof| roof.owner)
        .any(|owner| owner.height_m > 40.0);
    assert!(tower);
    let limits = wide();
    let top = ReliefMesh::rooftops(&[walls().1], street(), limits);
    assert!(top.walls > 0 && !top.indices.is_empty());
    assert!(
        top.vertices
            .iter()
            .any(|vertex| vertex.normal[3] == SOLAR as i8 || vertex.normal[3] == AIR_UNIT as i8)
    );
    let again = ReliefMesh::rooftops(&[walls().1], street(), limits);
    assert_eq!(top.vertices.len(), again.vertices.len());
    let tight = ReliefMesh::rooftops(
        &[walls().1],
        street(),
        ReliefLimits {
            triangles: 300,
            ..limits
        },
    );
    assert!(tight.triangles() <= 300);
}

#[test]
fn the_probe_holds_the_neighbours_around_the_camera() {
    let probe = Probe::around(&[walls().1], street());
    assert_eq!(probe.texels.len(), PROBE_CELLS * PROBE_CELLS);
    let filled = probe.texels.iter().filter(|texel| texel[3] > 0).count();
    assert!(filled > 100, "{filled}");
    assert!(probe.east.dot(probe.north).abs() < 1.0e-5);
}

#[test]
fn pitched_clay_roofs_get_an_eave_and_a_gutter() {
    let houses: Vec<Building> = (0..30)
        .map(|index| block(index, "house", 3.6, f64::from(index) * 20.0))
        .collect();
    let mesh = BuildingMesh::build(
        TileId::containing(14, LATITUDE, LONGITUDE),
        &houses,
        BuildingDetail::FULL,
        &StyleBook::default(),
        |_, _| 0.0,
    );
    let set = Arc::new(WallSet::of(&mesh));
    assert!(set.roofs.iter().any(|roof| roof.covering == Covering::Clay));
    let built = ReliefMesh::build(&[set], &StyleBook::default(), street(), wide());
    let tiles = built
        .vertices
        .iter()
        .filter(|vertex| vertex.normal[3] == TILES as i8)
        .count();
    assert!(tiles > 0);
}
