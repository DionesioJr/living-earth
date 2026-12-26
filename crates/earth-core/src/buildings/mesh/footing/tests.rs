use super::*;
use crate::buildings::{Building, BuildingDetail, BuildingMesh, StyleBook};
use crate::tile::TileId;

const LATITUDE: f64 = -7.89;
const LONGITUDE: f64 = -34.91;

fn ring(width: f64, depth: f64) -> Vec<LongitudeLatitude> {
    [(0.0, 0.0), (width, 0.0), (width, depth), (0.0, depth)]
        .map(|(x, y)| {
            [
                LONGITUDE + x / (METRES_PER_DEGREE * LATITUDE.to_radians().cos()),
                LATITUDE + y / METRES_PER_DEGREE,
            ]
        })
        .to_vec()
}

fn metres_north(latitude: f64) -> f64 {
    (latitude - LATITUDE) * METRES_PER_DEGREE
}

#[test]
fn the_floor_is_the_high_side_of_a_slope() {
    let footing = Stance::of(&ring(8.0, 12.0), |latitude, _| {
        10.0 + 0.2 * metres_north(latitude)
    });
    assert!((footing.floor_m - 12.4).abs() < 0.01, "{footing:?}");
    assert!((footing.lowest_m - 10.0).abs() < 0.01, "{footing:?}");
}

#[test]
fn one_spike_does_not_lift_the_floor() {
    let footing = Stance::of(&ring(20.0, 20.0), |latitude, longitude| {
        let is_spike = metres_north(latitude) < 0.5 && (longitude - LONGITUDE).abs() < 1e-6;
        if is_spike { 30.0 } else { 5.0 }
    });
    assert!((footing.floor_m - 5.0).abs() < 0.01, "{footing:?}");
}

#[test]
fn a_hump_in_the_middle_lifts_the_floor() {
    let footing = Stance::of(&ring(60.0, 60.0), |latitude, _| {
        let north = metres_north(latitude);
        if (10.0..50.0).contains(&north) {
            8.0
        } else {
            5.0
        }
    });
    assert!((footing.floor_m - 8.0).abs() < 0.01, "{footing:?}");
}

#[test]
fn a_steep_slope_limits_the_plinth() {
    let footing = Stance::of(&ring(10.0, 40.0), |latitude, _| {
        0.3 * metres_north(latitude)
    });
    assert!(footing.floor_m - footing.lowest_m < TALLEST_PLINTH_M + 1.0);
}

#[test]
fn on_a_slope_the_walls_start_at_the_floor_above_a_plinth_that_reaches_the_ground() {
    let building = Building {
        id: "block".to_owned(),
        source_height_m: Some(12.0),
        rings: vec![ring(30.0, 20.0)],
        ..Building::default()
    };
    let slope = |latitude: f64, _: f64| 0.1 * metres_north(latitude);
    let mesh = BuildingMesh::build(
        TileId::containing(14, LATITUDE, LONGITUDE),
        &[building],
        BuildingDetail::FULL,
        &StyleBook::default(),
        slope,
    );
    let level = |index: usize| {
        f64::from(mesh.vertices[index].position[2]) / f64::from(i16::MAX) * mesh.reach.z
    };
    let footing = Stance::of(&ring(30.0, 20.0), slope);
    let heights: Vec<f64> = (0..mesh.vertices.len()).map(level).collect();
    let highest = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let lowest = heights.iter().copied().fold(f64::INFINITY, f64::min);
    assert!((highest - footing.floor_m - 12.0).abs() < 0.05, "{highest}");
    assert!(lowest < footing.lowest_m - 2.0, "{lowest}");
    let stone = |code: u16| code & 7 == 4 && (code >> 3) & 7 == 6 && (code >> 6) & 3 == 3;
    assert!(mesh.vertices.iter().any(|vertex| stone(vertex.facade[3])));
}
