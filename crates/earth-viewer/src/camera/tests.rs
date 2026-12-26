use earth_core::solar::greenwich_sidereal_angle;
use earth_core::stars::j2000_to_earth_fixed;
use earth_core::time::{CivilTime, Instant};

use super::*;
use crate::clock::Clock;
use crate::places::PLACES;

fn system() -> SolarSystem {
    let when = CivilTime {
        year: 2026,
        month: 12,
        day: 24,
        hour: 12,
        minute: 0,
    };
    SolarSystem::at(Instant::from_civil(when), 0)
}

fn advance(camera: &mut Camera, seconds: f64) {
    for _ in 0..(seconds / 0.02) as usize {
        camera.update(0.02, 0.0, 0.0, Motion::default());
    }
}

#[test]
fn holds_requested_altitude_above_high_ground() {
    let system = system();
    for tilt in [0.0, 60.0] {
        let mut camera = Camera::new(27.988, 86.925, 20_000.0, tilt, 30.0);
        camera.update(0.1, 8_700.0, 8_700.0, Motion::default());
        let pose = camera.pose(&system, |_, _| 8_700.0);
        assert!((pose.geodetic.height_m - 20_000.0).abs() < 1.0);
    }
}

#[test]
fn never_goes_below_the_surface() {
    let system = system();
    let mut camera = Camera::new(0.0, 0.0, 1_000.0, 85.0, 0.0);
    camera.zoom(200.0);
    advance(&mut camera, 5.0);
    let pose = camera.pose(&system, |_, _| 3_000.0);
    assert!(pose.geodetic.height_m >= 3_000.0 + MIN_CLEARANCE_M - 1e-6);
}

#[test]
fn zoom_spans_surface_to_solar_system() {
    let system = system();
    let mut camera = Camera::new(0.0, 0.0, 1_000.0, 0.0, 0.0);
    camera.zoom(-500.0);
    advance(&mut camera, 5.0);
    assert!(camera.pose(&system, |_, _| 0.0).eye.length() > 1.0e13);
}

#[test]
fn flight_crosses_antimeridian_and_arrives() {
    let system = system();
    let mut camera = Camera::new(0.0, 170.0, 1.0e6, 0.0, 0.0);
    camera.fly_to_coordinates(10.0, -170.0, Some(50_000.0), &system);
    for _ in 0..200 {
        camera.update(0.05, 0.0, 0.0, Motion::default());
        assert!(camera.focus().1.abs() > 169.0);
    }
    let pose = camera.pose(&system, |_, _| 0.0);
    assert!((camera.focus().0 - 10.0).abs() < 1e-9);
    assert!((camera.focus().1 + 170.0).abs() < 1e-9);
    assert!((pose.geodetic.height_m - 50_000.0).abs() < 1.0);
}

#[test]
fn dragging_moves_the_globe_with_the_pointer() {
    let mut camera = Camera::new(0.0, 0.0, 1.0e6, 0.0, 0.0);
    camera.drag(100.0, 0.0, 800.0);
    assert!(camera.focus().1 < 0.0);
    camera.drag(0.0, 100.0, 800.0);
    assert!(camera.focus().0 > 0.0);
}

#[test]
fn dragging_on_the_ground_pulls_the_scene_with_the_pointer() {
    let mut camera = Camera::new(0.0, 0.0, 1.0e3, 0.0, 0.0);
    camera.place_walker(Geodetic::new(0.0, 0.0, 100.0), 90.0, 0.0);
    camera.drag(100.0, 100.0, 800.0);
    let (_, heading, pitch) = camera.walker_view().unwrap();
    assert!(heading < 90.0 && pitch > 0.0);
}

#[test]
fn travels_to_every_body_and_back_to_the_same_place() {
    let system = system();
    let mut camera = Camera::new(-8.0, -35.0, 5.0e4, 0.0, 0.0);
    for body in Body::ALL.into_iter().filter(|body| *body != Body::Earth) {
        camera.fly_to_body(body, &system);
        advance(&mut camera, 7.0);
        let eye = camera.pose(&system, |_, _| 0.0).eye;
        let radii = eye.distance(system.position(body)) / body.mean_radius_m();
        assert!((3.9..=7.6).contains(&radii), "{body:?} {radii}");
        camera.zoom(100.0);
        advance(&mut camera, 3.0);
        let eye = camera.pose(&system, |_, _| 0.0).eye;
        assert!(eye.distance(system.position(body)) > body.mean_radius_m() * 1.1);
    }
    camera.fly_to_body(Body::Earth, &system);
    advance(&mut camera, 7.0);
    assert!((camera.focus().0 + 8.0).abs() < 1e-6);
    let pose = camera.pose(&system, |_, _| 0.0);
    assert!((pose.geodetic.height_m - DEFAULT_EARTH_ALTITUDE_M).abs() < 10.0);
}

#[test]
fn changing_destination_midway_does_not_jump() {
    let system = system();
    let mut camera = Camera::new(0.0, 0.0, 2.0e7, 0.0, 0.0);
    camera.fly_to_body(Body::Neptune, &system);
    advance(&mut camera, 2.0);
    for next in [Body::Mars, Body::Neptune, Body::Earth] {
        let before = camera.pose(&system, |_, _| 0.0).eye;
        let range = camera.view.range;
        camera.fly_to_body(next, &system);
        camera.update(1e-6, 0.0, 0.0, Motion::default());
        let after = camera.pose(&system, |_, _| 0.0).eye;
        assert!(before.distance(after) < range * 0.01, "{next:?}");
        advance(&mut camera, 1.0);
    }
}

#[test]
fn changing_mode_keeps_the_position() {
    let system = system();
    let mut camera = Camera::new(-3.9, -32.4, 9_000.0, 60.0, 40.0);
    camera.update(0.1, 0.0, 0.0, Motion::default());
    let before = camera.pose(&system, |_, _| 0.0);
    camera.enter_mode(CameraMode::Free, &before, 0.0);
    let free = camera.pose(&system, |_, _| 0.0);
    assert!(free.eye.distance(before.eye) < 0.01);
    assert!(free.forward.distance(before.forward) < 1e-6);
    camera.enter_mode(CameraMode::Orbit, &free, 0.0);
    let orbit = camera.pose(&system, |_, _| 0.0);
    assert!(orbit.eye.distance(before.eye) < 0.1);
    assert!(orbit.forward.distance(before.forward) < 1e-6);
    let (latitude, longitude) = camera.focus();
    camera.enter_mode(CameraMode::Ground, &orbit, 0.0);
    for _ in 0..200 {
        camera.update(0.05, 0.0, 0.0, Motion::default());
    }
    let ground = camera.pose(&system, |_, _| 0.0);
    assert!((ground.geodetic.latitude_deg - latitude).abs() < 1e-9);
    assert!((ground.geodetic.longitude_deg - longitude).abs() < 1e-9);
    assert!((ground.geodetic.height_m - 1.8).abs() < 0.01);
    camera.enter_mode(CameraMode::Orbit, &ground, 0.0);
    assert_eq!(camera.mode(), CameraMode::Orbit);
}

fn run_clock(camera: &mut Camera, clock: &mut Clock, frames: usize) {
    for _ in 0..frames {
        let before = clock.now();
        clock.advance(1.0 / 60.0);
        let system = SolarSystem::at(clock.now(), 0);
        let altitude = camera.pose(&system, |_, _| 0.0).geodetic.height_m;
        let turn = greenwich_sidereal_angle(clock.now()) - greenwich_sidereal_angle(before);
        camera.stay_among_stars(wrap_longitude(turn.to_degrees()), altitude);
        camera.update(1.0 / 60.0, 0.0, 0.0, Motion::default());
    }
}

fn hourly_clock() -> Clock {
    let mut clock = Clock::fixed(Instant::from_civil(CivilTime {
        year: 2026,
        month: 12,
        day: 25,
        hour: 12,
        minute: 0,
    }));
    for _ in 0..3 {
        clock.faster();
    }
    assert_eq!(clock.rate(), 3_600.0);
    clock
}

fn star_pixels(camera: &Camera, clock: &Clock) -> Vec<(f64, f64)> {
    let system = SolarSystem::at(clock.now(), 0);
    let pose = camera.pose(&system, |_, _| 0.0);
    let to_earth_fixed = j2000_to_earth_fixed(clock.now());
    let focal = 500.0 / (VERTICAL_FOV / 2.0).tan();
    (0..200)
        .map(|index| {
            let index = f64::from(index);
            let star = Geodetic::new((index * 0.71).sin() * 80.0, index * 47.0, 0.0).up();
            let star = to_earth_fixed * star;
            let depth = star.dot(pose.forward);
            (
                star.dot(pose.right) / depth * focal,
                star.dot(pose.up) / depth * focal,
            )
        })
        .collect()
}

fn farthest_shift(before: &[(f64, f64)], after: &[(f64, f64)]) -> f64 {
    before
        .iter()
        .zip(after)
        .filter(|(from, _)| from.0.abs() < 800.0 && from.1.abs() < 500.0)
        .map(|(from, to)| (from.0 - to.0).hypot(from.1 - to.1))
        .fold(0.0, f64::max)
}

#[test]
fn earth_turns_below_a_camera_that_is_still_among_the_stars() {
    let mut clock = hourly_clock();
    let mut camera = Camera::new(-15.0, -50.0, 2.0e7, 40.0, 30.0);
    let before = star_pixels(&camera, &clock);
    run_clock(&mut camera, &mut clock, 60);
    let moved = wrap_longitude(camera.focus().1 + 50.0);
    let shift = farthest_shift(&before, &star_pixels(&camera, &clock));
    println!("longitude {moved}, estrelas {shift} pixels");
    assert!((moved + 15.041_07).abs() < 1.0e-4, "{moved}");
    assert!((camera.focus().0 + 15.0).abs() < 1.0e-12);
    assert!(shift < 0.01, "{shift}");
}

#[test]
fn camera_stays_over_the_same_place_in_low_orbit() {
    let mut clock = hourly_clock();
    let mut camera = Camera::new(-8.0, -35.0, 1.9e6, 0.0, 0.0);
    run_clock(&mut camera, &mut clock, 60);
    assert_eq!(camera.focus(), (-8.0, -35.0));
}

#[test]
fn leaving_low_orbit_starts_the_turn_gradually() {
    let mut clock = hourly_clock();
    let mut camera = Camera::new(0.0, 0.0, 1.5e6, 0.0, 0.0);
    camera.zoom(-9.0);
    let (mut longitude, mut speed) = (0.0, 0.0);
    for _ in 0..180 {
        run_clock(&mut camera, &mut clock, 1);
        let step = wrap_longitude(longitude - camera.focus().1);
        assert!((-1.0e-9..0.251).contains(&step), "{step}");
        assert!((step - speed).abs() < 0.25 / 4.0, "{speed} {step}");
        (longitude, speed) = (camera.focus().1, step);
    }
    assert!((speed - 0.250_68).abs() < 1.0e-4, "{speed}");
}

#[test]
fn dragging_and_zooming_work_while_the_earth_turns() {
    let mut clock = hourly_clock();
    let mut still = Camera::new(0.0, 0.0, 2.0e7, 0.0, 0.0);
    let mut dragged = Camera::new(0.0, 0.0, 2.0e7, 0.0, 0.0);
    dragged.drag(100.0, 0.0, 800.0);
    let offset = dragged.focus().1;
    dragged.zoom(1.0);
    run_clock(&mut still, &mut hourly_clock(), 60);
    run_clock(&mut dragged, &mut clock, 60);
    assert!(offset < 0.0);
    assert!((dragged.focus().1 - still.focus().1 - offset).abs() < 1.0e-9);
    assert!((dragged.view.range - dragged.target_range).abs() < 5_000.0);
}

#[test]
fn flying_to_a_place_arrives_there_while_time_runs_fast() {
    let mut clock = hourly_clock();
    let mut camera = Camera::new(0.0, 100.0, 2.0e7, 0.0, 0.0);
    run_clock(&mut camera, &mut clock, 30);
    let system = SolarSystem::at(clock.now(), 0);
    camera.fly_to_coordinates(-8.05, -34.9, Some(5_000.0), &system);
    run_clock(&mut camera, &mut clock, 420);
    assert!((camera.focus().0 + 8.05).abs() < 1.0e-9);
    assert!((camera.focus().1 + 34.9).abs() < 1.0e-9);
}

#[test]
fn stars_stay_still_around_other_bodies_and_on_the_way_to_them() {
    let mut clock = hourly_clock();
    let mut camera = Camera::new(0.0, 0.0, 2.0e7, 0.0, 0.0);
    camera.fly_to_body(Body::Moon, &SolarSystem::at(clock.now(), 0));
    let mut eye = DVec3::ZERO;
    for frame in 0..420 {
        run_clock(&mut camera, &mut clock, 1);
        let system = SolarSystem::at(clock.now(), 0);
        let pose = camera.pose(&system, |_, _| 0.0);
        let inertial = j2000_to_earth_fixed(clock.now()).transpose() * pose.eye;
        let range = camera.view.range;
        assert!(
            frame == 0 || inertial.distance(eye) < range * 0.2,
            "{frame}"
        );
        eye = inertial;
    }
    let before = star_pixels(&camera, &clock);
    run_clock(&mut camera, &mut clock, 60);
    let shift = farthest_shift(&before, &star_pixels(&camera, &clock));
    assert!(shift < 0.01, "{shift}");
    let system = SolarSystem::at(clock.now(), 0);
    let eye = camera.pose(&system, |_, _| 0.0).eye;
    let radii = eye.distance(system.position(Body::Moon)) / Body::Moon.mean_radius_m();
    assert!((3.9..=4.1).contains(&radii), "{radii}");
}

#[test]
fn a_turned_pose_matches_the_turned_camera() {
    let system = system();
    let mut camera = Camera::new(20.0, 170.0, 2.0e7, 50.0, 70.0);
    let expected = camera.pose(&system, |_, _| 0.0).turned_west(-30.0);
    let turned = camera.stay_among_stars(-30.0, 2.0e7);
    let pose = camera.pose(&system, |_, _| 0.0);
    assert_eq!(turned, -30.0);
    assert!(pose.eye.distance(expected.eye) < 1.0e-6);
    assert!(pose.forward.distance(expected.forward) < 1.0e-12);
    assert!((pose.geodetic.longitude_deg - expected.geodetic.longitude_deg).abs() < 1.0e-9);
}

#[test]
fn places_end_in_free_flight_facing_the_relief() {
    let system = system();
    let mut camera = Camera::new(0.0, 0.0, 2.0e7, 0.0, 0.0);
    for place in &PLACES {
        let pose = camera.pose(&system, |_, _| 0.0);
        camera.enter_mode(CameraMode::Orbit, &pose, 0.0);
        camera.fly_to_place(place, &system);
        advance(&mut camera, 10.0);
        assert_eq!(camera.mode(), CameraMode::Free);
        assert_eq!(camera.focus(), (place.latitude, place.longitude));
    }
}
