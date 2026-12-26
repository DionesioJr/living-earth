use super::*;
use crate::vector_tiles::{CycleLane, StreetMarks};

fn street(bridge: bool, tunnel: bool, points: Vec<[f64; 2]>) -> Street {
    Street {
        id: 1,
        name: None,
        class: StreetClass::Primary,
        bridge,
        tunnel,
        oneway: false,
        layer: 0,
        source_width_m: None,
        points,
        marks: StreetMarks::default(),
    }
}

fn tile() -> TileId {
    TileId::containing(14, -8.12, -34.9)
}

fn eastward() -> Vec<[f64; 2]> {
    vec![[-34.900, -8.12], [-34.899, -8.12]]
}

fn heights(mesh: &StreetMesh) -> Vec<f64> {
    let scale = mesh.reach.z / f64::from(i16::MAX);
    let heights = mesh.vertices.iter().step_by(2);
    heights
        .map(|vertex| f64::from(vertex.position[2]) * scale)
        .collect()
}

#[test]
fn follows_the_ground_in_short_pieces() {
    let ground = |_: f64, longitude: f64| (longitude + 34.9) * 10_000.0;
    let mesh = StreetMesh::build(tile(), &[street(false, false, eastward())], 0, ground);
    assert_eq!(mesh.vertices.len(), 14);
    assert_eq!(mesh.indices.len(), 6 * 6);
    let heights = heights(&mesh);
    assert!(heights.is_sorted());
    assert!((heights[6] - 10.0).abs() < 0.01 && (heights[3] - 5.0).abs() < 0.01);
}

#[test]
fn bridges_cross_over_the_water_and_tunnels_are_hidden() {
    let valley = |_: f64, longitude: f64| {
        if (-34.8998..-34.8992).contains(&longitude) {
            -1.0
        } else {
            4.0
        }
    };
    let bridge = StreetMesh::build(tile(), &[street(true, false, eastward())], 0, valley);
    assert!(heights(&bridge).iter().all(|h| (h - 4.0).abs() < 0.01));
    let road = StreetMesh::build(tile(), &[street(false, false, eastward())], 0, valley);
    assert!(heights(&road).iter().any(|h| *h < 0.0));
    let tunnel = StreetMesh::build(tile(), &[street(false, true, eastward())], 0, valley);
    assert!(tunnel.indices.is_empty());
}

#[test]
fn marks_stop_before_junctions_and_sidewalks_only_where_tagged() {
    let mut avenue = street(false, false, eastward());
    avenue.points.insert(1, [-34.8995, -8.12]);
    let mut side = street(false, false, vec![[-34.8995, -8.12], [-34.8995, -8.119]]);
    side.id = 2;
    let plain = StreetMesh::build(tile(), &[avenue.clone(), side.clone()], 0, |_, _| 0.0);
    assert!(plain.vertices.iter().all(|vertex| vertex.paint == 0));
    avenue.marks.paint_from_m = Some(100.0);
    avenue.marks.lanes = Some(2);
    let mesh = StreetMesh::build(tile(), &[avenue.clone(), side], 0, |_, _| 0.0);
    let painted: Vec<_> = mesh.vertices.iter().filter(|v| v.paint != 0).collect();
    let lowest = painted.iter().map(|v| v.clearance[0].min(v.clearance[1]));
    assert_eq!(lowest.min(), Some(-60));
    assert_eq!(painted[0].along_m, 100.0);
    avenue.marks.sidewalk = Some(Sidewalk::Left);
    let one = StreetMesh::build(tile(), &[avenue.clone()], 0, |_, _| 0.0);
    avenue.marks.sidewalk = None;
    let none = StreetMesh::build(tile(), &[avenue], 0, |_, _| 0.0);
    assert!(one.indices.len() > none.indices.len());
    let walk = StreetSurface::Sidewalk as i8;
    assert!(none.vertices.iter().all(|vertex| vertex.surface != walk));
}

#[test]
fn corners_keep_the_width_and_minor_streets_can_be_skipped() {
    let corner = vec![[-34.9, -8.12], [-34.8999, -8.12], [-34.8999, -8.1199]];
    let streets = [street(false, false, corner)];
    let mesh = StreetMesh::build(tile(), &streets, 0, |_, _| 0.0);
    let [east, north] = mesh.vertices[2].side.map(f64::from);
    let length = east.hypot(north) / f64::from(i8::MAX) * LONGEST_SIDE;
    assert!((length - 2.0_f64.sqrt()).abs() < 0.05, "{length}");
    let highways = StreetMesh::build(tile(), &streets, 14, |_, _| 0.0);
    assert!(highways.indices.is_empty());
}

#[test]
fn the_tag_chooses_the_floor_and_the_class_fills_what_is_missing() {
    let of = StreetSurface::of;
    assert_eq!(of(StreetClass::Residential, None), StreetSurface::Asphalt);
    assert_eq!(
        of(StreetClass::Residential, Some("sett")),
        StreetSurface::Sett
    );
    assert_eq!(
        of(StreetClass::Residential, Some("unpaved")),
        StreetSurface::Earth
    );
    assert_eq!(
        of(StreetClass::Primary, Some("concrete")),
        StreetSurface::Concrete
    );
    assert_eq!(of(StreetClass::Track, None), StreetSurface::Earth);
    assert_eq!(of(StreetClass::Track, Some("paved")), StreetSurface::Block);
    assert_eq!(
        of(StreetClass::Pedestrian, Some("paved")),
        StreetSurface::Block
    );
    assert_eq!(
        of(StreetClass::Service, Some("gravel")),
        StreetSurface::Gravel
    );
}

#[test]
fn paint_and_cycle_lanes_only_on_smooth_floors() {
    let mut avenue = street(false, false, eastward());
    avenue.marks.paint_from_m = Some(0.0);
    avenue.marks.lanes = Some(2);
    avenue.marks.cycle_left = Some(CycleLane::Lane);
    avenue.marks.cycle_right = Some(CycleLane::Track);
    let mesh = StreetMesh::build(tile(), &[avenue.clone()], 0, |_, _| 0.0);
    assert!(
        mesh.vertices
            .iter()
            .all(|v| v.paint != 0 && has_cycle_lane(v.look))
    );
    assert_eq!(mesh.vertices[0].look & 0b1100, 0b0100);
    avenue.marks.surface = Some("sett".to_owned());
    avenue.marks.surface_estimated = true;
    let mesh = StreetMesh::build(tile(), &[avenue], 0, |_, _| 0.0);
    assert!(
        mesh.vertices
            .iter()
            .all(|v| v.paint == 0 && !has_cycle_lane(v.look))
    );
    assert!(mesh.vertices.iter().all(|v| is_estimated(v.look)));
}

#[test]
fn outer_streets_wear_more_than_avenues_and_the_same_way_every_time() {
    let avenue = street(false, false, eastward());
    let mut outer = avenue.clone();
    outer.class = StreetClass::Residential;
    outer.marks.outskirts = true;
    let wear = |street: &Street| {
        StreetMesh::build(tile(), std::slice::from_ref(street), 0, |_, _| 0.0).vertices[0].look
    };
    assert_eq!(wear(&avenue) & 3, 0);
    assert_eq!(wear(&outer) & 3, 3);
    assert_eq!(wear(&outer), wear(&outer));
}
