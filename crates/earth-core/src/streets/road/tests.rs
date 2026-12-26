use super::*;
use crate::vector_tiles::StreetMarks;

const LATITUDE: f64 = -8.12;
const WEST: f64 = -34.900;
const EAST: f64 = -34.899;

fn street(id: i64, from_cm: f64, to_cm: f64) -> Street {
    Street {
        id,
        name: None,
        class: StreetClass::Residential,
        bridge: false,
        tunnel: false,
        oneway: false,
        layer: 0,
        source_width_m: Some(8.0),
        points: vec![[WEST, LATITUDE], [EAST, LATITUDE]],
        marks: StreetMarks::default(),
        axis: vec![
            [WEST, LATITUDE, from_cm, 80.0, 80.0],
            [EAST, LATITUDE, to_cm, 80.0, 80.0],
        ],
        before: None,
        after: None,
    }
}

fn point(streets: &[Street], north_m: f64, not_above_m: f64) -> Option<RoadPoint> {
    let tile = TileId::containing(LEVEL, LATITUDE, -34.8995);
    let latitude = LATITUDE + north_m / 110_600.0;
    TileRoads::new(tile, streets).point_at(latitude, -34.8995, not_above_m)
}

#[test]
fn height_follows_the_profile_the_crown_and_the_lift() {
    let streets = [street(1, 1_000.0, 1_200.0)];
    let centre = point(&streets, 0.0, f64::INFINITY).unwrap();
    let lift = surface_lift_m(StreetClass::Residential.draw_order());
    assert!(
        (centre.height_m - 11.0 - lift).abs() < 0.005,
        "{}",
        centre.height_m
    );
    let edge = point(&streets, 3.9, f64::INFINITY).unwrap();
    assert!((centre.height_m - edge.height_m - 0.078).abs() < 0.004);
    assert!((edge.from_axis_m - 3.9).abs() < 0.05);
    assert!(point(&streets, 4.3, f64::INFINITY).is_none());
}

#[test]
fn the_normal_leans_against_the_climb() {
    let streets = [street(1, 1_000.0, 2_100.0)];
    let found = point(&streets, 0.0, f64::INFINITY).unwrap();
    let frame = Geodetic::new(LATITUDE, -34.8995, 0.0).enu_frame();
    let grade = -found.normal.dot(frame.east) / found.normal.dot(frame.up);
    assert!((grade - 11.0 / 110.2).abs() < 0.002, "{grade}");
}

#[test]
fn the_height_limit_chooses_the_road_under_a_viaduct() {
    let mut viaduct = street(2, 900.0, 900.0);
    viaduct.bridge = true;
    let streets = [street(1, 200.0, 200.0), viaduct];
    assert!(point(&streets, 0.0, f64::INFINITY).unwrap().is_bridge);
    assert!(!point(&streets, 0.0, 5.0).unwrap().is_bridge);
    assert!(point(&streets, 0.0, 1.0).is_none());
}

#[test]
fn the_wider_class_covers_a_side_street_a_little_above_it() {
    let mut avenue = street(2, 1_000.0, 1_000.0);
    avenue.class = StreetClass::Primary;
    let streets = [street(1, 1_008.0, 1_008.0), avenue];
    let found = point(&streets, 0.0, f64::INFINITY).unwrap();
    assert_eq!(found.class, StreetClass::Primary);
}
