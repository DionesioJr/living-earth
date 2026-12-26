mod bridge;
mod pavement;
mod railway;
mod remarkable;

use std::sync::Arc;

use glam::DVec2;

use super::{Footing, Sheet, Shown, World};
use crate::buildings::{Building, StyleBook};
use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;

const WALKER: f64 = 0.4;
const FLYER: f64 = 0.5;

pub(super) fn tile() -> TileId {
    TileId::containing(14, -8.0631, -34.8711)
}

pub(super) fn frame() -> EnuFrame {
    let bounds = tile().bounds();
    Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame()
}

pub(super) fn lon_lat(x: f64, y: f64) -> [f64; 2] {
    let place = Geodetic::from_ecef(frame().to_ecef(glam::DVec3::new(x, y, 0.0)));
    [place.longitude_deg, place.latitude_deg]
}

pub(super) fn world_of(sheet: Sheet) -> World {
    let origin = Geodetic::from_ecef(frame().origin);
    World::new(
        origin.latitude_deg,
        origin.longitude_deg,
        [Arc::new(sheet)],
        Shown::ALL,
        1.0,
    )
}

fn rectangle(west: f64, south: f64, east: f64, north: f64) -> Vec<(f64, f64)> {
    vec![(west, south), (east, south), (east, north), (west, north)]
}

fn building(height: f64, rings: &[Vec<(f64, f64)>], is_historic: bool) -> Building {
    Building {
        id: "test".to_owned(),
        kind: None,
        floors: None,
        source_height_m: Some(height),
        clearance_m: None,
        rings: rings
            .iter()
            .map(|ring| ring.iter().map(|(x, y)| lon_lat(*x, *y)).collect())
            .collect(),
        roof: None,
        facade: None,
        is_historic,
        design: None,
        ..Building::default()
    }
}

fn built(buildings: &[Building]) -> World {
    let mut sheet = Sheet::new(tile());
    sheet.add_buildings(tile(), buildings, &StyleBook::default(), |_, _| 0.0);
    world_of(sheet)
}

fn block(height: f64, west: f64, south: f64, east: f64, north: f64) -> Building {
    building(height, &[rectangle(west, south, east, north)], false)
}

fn walk(world: &World, from: DVec2, step: DVec2, frames: usize) -> Vec<Footing> {
    let mut here = Footing {
        at: from,
        feet: 0.0,
    };
    (0..frames)
        .map(|_| {
            here = world.walk(here, here.at + step, WALKER, &|_| 0.0);
            here
        })
        .collect()
}

fn distance_to_rectangle(at: DVec2, west: f64, south: f64, east: f64, north: f64) -> f64 {
    let low = DVec2::new(west, south);
    let high = DVec2::new(east, north);
    at.distance(at.clamp(low, high))
}

#[test]
fn walking_into_a_wall_slides_along_it_at_any_angle_and_speed() {
    let world = built(&[block(9.0, -100.0, 0.0, 100.0, 10.0)]);
    for degrees in [5.0_f64, 20.0, 45.0, 70.0, 88.0] {
        for speed in [0.03, 0.4, 3.0, 25.0] {
            let angle = degrees.to_radians();
            let step = DVec2::new(angle.cos(), angle.sin()) * speed;
            let path = walk(&world, DVec2::new(-50.0, -3.0), step, 200);
            for footing in &path {
                let gap = distance_to_rectangle(footing.at, -100.0, 0.0, 100.0, 10.0);
                assert!(gap > WALKER - 0.12, "{degrees} {speed}: {gap}");
                assert!(
                    footing.at.y < 0.0 || footing.at.x > 100.0,
                    "{degrees} {speed}: {}",
                    footing.at
                );
            }
            let end = path.last().unwrap().at;
            let wanted = (step.x * 200.0).min(90.0);
            assert!(
                end.x + 50.0 > wanted * 0.6,
                "{degrees} {speed}: {end} {wanted}"
            );
        }
    }
}

#[test]
fn a_corner_holds_the_walker_without_trembling() {
    let world = built(&[
        block(9.0, 0.0, -20.0, 10.0, 10.0),
        block(9.0, -20.0, 0.0, 0.0, 10.0),
    ]);
    for degrees in [15.0_f64, 45.0, 75.0] {
        let angle = degrees.to_radians();
        let step = DVec2::new(angle.cos(), angle.sin()) * 0.6;
        let path = walk(&world, DVec2::new(-3.0, -3.0), step, 100);
        let settled = &path[60..];
        for pair in settled.windows(2) {
            assert!(
                pair[0].at.distance(pair[1].at) < 2.0e-3,
                "{degrees}: {} {}",
                pair[0].at,
                pair[1].at
            );
        }
        let end = settled.last().unwrap().at;
        assert!(end.x < -0.25 && end.y < -0.25, "{degrees}: {end}");
    }
}

#[test]
fn a_narrow_alley_lets_through_only_what_fits() {
    for (width, passes) in [(1.2, true), (0.95, true), (0.6, false)] {
        let world = built(&[
            block(9.0, -10.0, 0.0, 0.0, 30.0),
            block(9.0, width, 0.0, width + 10.0, 30.0),
        ]);
        let from = DVec2::new(width / 2.0 + 0.05, -3.0);
        let path = walk(&world, from, DVec2::new(0.02, 0.5), 100);
        let end = path.last().unwrap().at;
        assert_eq!(end.y > 30.0, passes, "{width}: {end}");
        for pair in path[80..].windows(2) {
            assert!(passes || pair[0].at.distance(pair[1].at) < 2.0e-3);
        }
    }
}

fn courtyard() -> World {
    let outer = rectangle(-20.0, -20.0, 20.0, 20.0);
    let hole = rectangle(-6.0, -6.0, 6.0, 6.0);
    built(&[building(9.0, &[outer, hole], false)])
}

#[test]
fn a_courtyard_keeps_the_walker_inside_its_walls() {
    let world = courtyard();
    assert!(world.can_stand(
        Footing {
            at: DVec2::ZERO,
            feet: 0.0
        },
        WALKER
    ));
    for degrees in (0..360).step_by(17) {
        let angle = f64::from(degrees).to_radians();
        let step = DVec2::new(angle.cos(), angle.sin()) * 1.7;
        for footing in walk(&world, DVec2::ZERO, step, 40) {
            assert!(footing.at.abs().max_element() < 6.0 - WALKER + 0.12);
        }
    }
}

#[test]
fn whoever_is_inside_the_walls_is_taken_to_the_street_not_to_the_courtyard() {
    let world = courtyard();
    let inside = Footing {
        at: DVec2::new(9.0, 0.0),
        feet: 0.0,
    };
    assert!(!world.can_stand(inside, WALKER));
    let free = world.place_to_stand(inside, WALKER, &|_| 0.0).unwrap();
    assert!(world.can_stand(free, WALKER));
    assert!(free.at.abs().max_element() > 20.0, "{}", free.at);
}

#[test]
fn fast_flight_at_five_frames_a_second_never_jumps_a_thin_wall() {
    let world = built(&[block(30.0, -50.0, 0.0, 50.0, 0.3)]);
    for speed in [20.0, 300.0, 3_000.0] {
        for degrees in [10.0_f64, 45.0, 90.0] {
            let angle = degrees.to_radians();
            let step = DVec2::new(angle.cos(), angle.sin()) * speed * 0.2;
            let mut eye = glam::DVec3::new(0.0, -15.0, 10.0);
            for _ in 0..30 {
                let next = world.slide(eye, eye + step.extend(0.0), FLYER);
                assert!(
                    next.y < 0.0 || next.x.abs() > 50.0,
                    "{speed} {degrees}: {next}"
                );
                eye = next;
                if eye.x.abs() > 50.0 {
                    break;
                }
            }
        }
    }
}

#[test]
fn flight_stops_on_a_roof_and_passes_above_it() {
    let world = built(&[block(12.0, -10.0, -10.0, 10.0, 10.0)]);
    let above = glam::DVec3::new(0.0, 0.0, 40.0);
    let landed = world.slide(above, glam::DVec3::new(0.0, 0.0, 2.0), FLYER);
    assert!((landed.z - 12.0 - FLYER).abs() < 0.05, "{landed}");
    let across = glam::DVec3::new(-30.0, 0.0, 13.0);
    let end = world.slide(across, glam::DVec3::new(30.0, 0.0, 13.0), FLYER);
    assert!((end.x - 30.0).abs() < 1.0e-6, "{end}");
}

#[test]
fn roofs_carry_those_above_and_are_not_climbed_from_the_street() {
    let world = built(&[block(6.0, 0.0, -10.0, 20.0, 10.0)]);
    let street = DVec2::new(-0.5, 0.0);
    assert_eq!(world.support(street, 0.0, 0.0, WALKER), 0.0);
    let on_top = DVec2::new(10.0, 0.0);
    assert!((world.support(on_top, 40.0, 0.0, WALKER) - 6.0).abs() < 0.02);
    let path = walk(&world, DVec2::new(-5.0, 0.0), DVec2::new(0.5, 0.0), 40);
    assert!(path.iter().all(|footing| footing.feet == 0.0));
    assert!(path.last().unwrap().at.x < 0.0);
}

#[test]
fn low_steps_and_stairs_are_climbed_and_high_ones_are_not() {
    let stairs: Vec<Building> = (0..12)
        .map(|step| {
            let west = f64::from(step) * 0.6;
            block(0.3 * f64::from(step + 1), west, -5.0, west + 0.6, 5.0)
        })
        .collect();
    let world = built(&stairs);
    let path = walk(&world, DVec2::new(-2.0, 0.0), DVec2::new(0.15, 0.0), 58);
    let top = path.last().unwrap();
    assert!((top.feet - 3.6).abs() < 0.05, "{} {}", top.at, top.feet);
    for (height, climbs) in [(0.4, true), (0.6, false)] {
        let world = built(&[block(height, 0.0, -5.0, 20.0, 5.0)]);
        let path = walk(&world, DVec2::new(-2.0, 0.0), DVec2::new(0.2, 0.0), 40);
        let end = path.last().unwrap();
        assert_eq!(end.at.x > 1.0, climbs, "{height}: {}", end.at);
    }
}

#[test]
fn pitched_roofs_and_domes_are_solid() {
    let house = built(&[building(6.0, &[rectangle(0.0, 0.0, 8.0, 20.0)], true)]);
    assert!(house.is_inside_building(DVec2::new(4.0, 10.0), 7.0, 7.0));
    assert!(!house.is_inside_building(DVec2::new(0.5, 10.0), 7.0, 7.0));
    let tower: Vec<(f64, f64)> = (0..8)
        .map(|side| {
            let angle = f64::from(side) / 8.0 * std::f64::consts::TAU;
            (3.0 * angle.cos(), 3.0 * angle.sin())
        })
        .collect();
    let tower = built(&[building(12.0, &[tower], true)]);
    assert!(tower.is_inside_building(DVec2::ZERO, 14.0, 14.0));
    assert!(!tower.is_inside_building(DVec2::ZERO, 18.0, 18.0));
}

#[test]
fn the_way_out_from_inside_a_building_is_free_and_short() {
    let world = built(&[block(60.0, -30.0, -8.0, 30.0, 8.0)]);
    let inside = glam::DVec3::new(0.0, 2.0, 30.0);
    assert!(!world.is_free(inside, FLYER));
    let out = world.way_out(inside, FLYER);
    assert!(world.is_free(out, FLYER), "{out}");
    assert!(out.distance(inside) < 10.0, "{out}");
}

#[test]
fn hidden_layers_do_not_collide() {
    let mut sheet = Sheet::new(tile());
    sheet.add_buildings(
        tile(),
        &[block(9.0, -5.0, -5.0, 5.0, 5.0)],
        &StyleBook::default(),
        |_, _| 0.0,
    );
    let origin = Geodetic::from_ecef(frame().origin);
    let shown = Shown {
        buildings: false,
        ..Shown::ALL
    };
    let world = World::new(
        origin.latitude_deg,
        origin.longitude_deg,
        [Arc::new(sheet)],
        shown,
        1.0,
    );
    assert!(world.is_free(glam::DVec3::new(0.0, 0.0, 3.0), FLYER));
}
