mod real_data;

use std::sync::Arc;

use earth_core::buildings::{Building, StyleBook};
use earth_core::collision::{Sheet, Shown};
use earth_core::geodesy::Geodetic;
use earth_core::solar::SolarSystem;
use earth_core::tile::TileId;
use earth_core::time::{CivilTime, Instant};

use super::*;
use crate::camera::{CameraMode, Sight, Viewport};
use crate::helicopter::Helicopter;
use crate::walker::Motion;

const FRAME: f64 = 1.0 / 30.0;
const LATITUDE: f64 = -8.0631;
const LONGITUDE: f64 = -34.8711;
const METRES_PER_DEGREE: f64 = 110_600.0;

fn system() -> SolarSystem {
    let noon = CivilTime {
        year: 2026,
        month: 12,
        day: 25,
        hour: 12,
        minute: 0,
    };
    SolarSystem::at(Instant::from_civil(noon), 0)
}

fn moved(east: f64, north: f64) -> (f64, f64) {
    let scale = METRES_PER_DEGREE * LATITUDE.to_radians().cos();
    (
        LATITUDE + north / METRES_PER_DEGREE,
        LONGITUDE + east / scale,
    )
}

fn block(height: f64, west: f64, south: f64, east: f64, north: f64) -> Building {
    let corner = |x, y| {
        let (latitude, longitude) = moved(x, y);
        [longitude, latitude]
    };
    Building {
        id: "test".to_owned(),
        kind: None,
        floors: None,
        source_height_m: Some(height),
        clearance_m: None,
        rings: vec![vec![
            corner(west, south),
            corner(east, south),
            corner(east, north),
            corner(west, north),
        ]],
        roof: None,
        facade: None,
        is_historic: false,
        design: None,
        ..Building::default()
    }
}

struct Stage {
    sheets: Vec<Arc<Sheet>>,
    system: SolarSystem,
    shown: Shown,
}

impl Stage {
    fn new(buildings: &[Building]) -> Self {
        let tile = TileId::containing(14, LATITUDE, LONGITUDE);
        let mut sheet = Sheet::new(tile);
        sheet.add_buildings(tile, buildings, &StyleBook::default(), |_, _| 0.0);
        Self {
            sheets: vec![Arc::new(sheet)],
            system: system(),
            shown: Shown::ALL,
        }
    }

    fn world(&self, camera: &Camera) -> World {
        let (latitude, longitude) = camera.focus();
        let sheets = self.sheets.iter().cloned();
        World::new(latitude, longitude, sheets, self.shown, 1.0)
    }

    fn frame(&self, camera: &mut Camera, seconds: f64, motion: Motion) -> Geodetic {
        let flat = |_: f64, _: f64| 0.0;
        let scene = Scene {
            system: &self.system,
            floor: &flat,
            surface: &flat,
            viewport: Viewport {
                width: 1600.0,
                height: 1000.0,
            },
        };
        match camera.flying_walker() {
            Some(mut walker) => {
                walker.fly_helicopter(seconds, motion, flat);
                camera.follow(walker);
            }
            None => camera.update(seconds, 0.0, 0.0, motion),
        }
        camera.animate(seconds, &scene);
        let world = self.world(camera);
        camera.collide(&world, seconds, &scene);
        camera.pose(&self.system, flat).geodetic
    }

    fn is_free(&self, camera: &Camera, eye: Geodetic, radius: f64) -> bool {
        let world = self.world(camera);
        let at = world.local(eye.latitude_deg, eye.longitude_deg, eye.height_m);
        world.is_free(at, radius - 0.02)
    }
}

fn standing(east: f64, north: f64, height: f64, heading: f64) -> Camera {
    let (latitude, longitude) = moved(east, north);
    let mut camera = Camera::new(latitude, longitude, height, 0.0, heading);
    camera.place_walker(Geodetic::new(latitude, longitude, height), heading, 0.0);
    camera
}

fn north_of_start(eye: Geodetic) -> f64 {
    (eye.latitude_deg - LATITUDE) * METRES_PER_DEGREE
}

fn forward(fast: bool) -> Motion {
    Motion {
        forward: 1.0,
        fast,
        ..Motion::default()
    }
}

#[test]
fn walking_off_a_roof_falls_to_the_street() {
    let stage = Stage::new(&[block(9.0, -10.0, -10.0, 10.0, 0.0)]);
    let mut camera = standing(0.0, -3.0, 20.0, 0.0);
    camera.land();
    let mut eye = stage.frame(&mut camera, FRAME, Motion::default());
    for _ in 0..200 {
        eye = stage.frame(&mut camera, FRAME, Motion::default());
    }
    assert!((eye.height_m - 10.8).abs() < 0.1, "{}", eye.height_m);
    let mut falling_frames = 0;
    for _ in 0..600 {
        let before = eye.height_m;
        eye = stage.frame(&mut camera, FRAME, forward(true));
        assert!(before - eye.height_m < 1.0);
        falling_frames += usize::from(before - eye.height_m > 0.05);
        assert!(stage.is_free(&camera, eye, 0.3));
    }
    assert!((eye.height_m - 1.8).abs() < 0.05, "{}", eye.height_m);
    assert!(falling_frames > 10, "{falling_frames}");
}

#[test]
fn starting_inside_a_building_leaves_it_gently() {
    for mode in [CameraMode::Ground, CameraMode::Free] {
        let stage = Stage::new(&[block(30.0, -10.0, -10.0, 10.0, 10.0)]);
        let mut camera = standing(2.0, 0.0, 1.8, 0.0);
        if mode == CameraMode::Ground {
            camera.land();
        }
        let first = stage.frame(&mut camera, FRAME, Motion::default());
        assert!(north_of_start(first).abs() < 3.0);
        let mut eye = first;
        for _ in 0..200 {
            let before = eye;
            eye = stage.frame(&mut camera, FRAME, forward(true));
            let jump = before.to_ecef().distance(eye.to_ecef());
            assert!(jump < 3.0, "{mode:?}: {jump}");
        }
        assert!(stage.is_free(&camera, eye, 0.35), "{mode:?}");
    }
}

#[test]
fn a_helicopter_climbs_or_slides_past_a_tower() {
    let stage = Stage::new(&[block(90.0, -30.0, 60.0, 30.0, 80.0)]);
    let mut camera = standing(0.0, 0.0, 50.0, 0.0);
    camera.take_off(Helicopter::new(50.0, 150.0));
    for _ in 0..300 {
        let eye = stage.frame(&mut camera, 0.2, Motion::default());
        assert!(
            stage.is_free(&camera, eye, HELICOPTER_RADIUS_M - 0.5),
            "{} {}",
            north_of_start(eye),
            eye.height_m
        );
    }
    let eye = stage.frame(&mut camera, 0.2, Motion::default());
    assert!(north_of_start(eye) > 100.0, "{}", north_of_start(eye));
}

#[test]
fn zooming_and_tilting_the_map_never_end_inside_a_tower() {
    let towers = [
        block(120.0, -15.0, -15.0, 15.0, 15.0),
        block(40.0, -60.0, -80.0, 60.0, -50.0),
    ];
    let stage = Stage::new(&towers);
    for (tilt, heading) in [(0.0, 0.0), (45.0, 0.0), (75.0, 0.0), (80.0, 140.0)] {
        let mut camera = Camera::new(LATITUDE, LONGITUDE, 600.0, tilt, heading);
        for _ in 0..40 {
            stage.frame(&mut camera, FRAME, Motion::default());
        }
        for step in 0..400 {
            if step % 10 == 0 {
                camera.zoom(1.0);
            }
            let eye = stage.frame(&mut camera, FRAME, Motion::default());
            assert!(
                stage.is_free(&camera, eye, MAP_RADIUS_M),
                "zoom {tilt} {heading} {step}: {}",
                eye.height_m
            );
        }
        for step in 0..300 {
            camera.turn(0.0, 0.5);
            let eye = stage.frame(&mut camera, FRAME, Motion::default());
            assert!(
                stage.is_free(&camera, eye, MAP_RADIUS_M),
                "tilt {tilt} {heading} {step}: {}",
                eye.height_m
            );
        }
    }
}

#[test]
fn a_search_arrival_ends_outside_buildings_in_every_mode() {
    let stage = Stage::new(&[block(30.0, -40.0, -60.0, 40.0, 10.0)]);
    for mode in [
        CameraMode::Orbit,
        CameraMode::Free,
        CameraMode::Ground,
        CameraMode::Helicopter,
    ] {
        let mut camera = Camera::new(-8.0, -34.9, 5_000.0, 0.0, 0.0);
        let sight = Sight {
            latitude: LATITUDE,
            longitude: LONGITUDE,
            distance_m: 40.0,
            tilt_deg: 60.0,
        };
        camera.fly_to_sight(sight, mode, None, &system());
        let mut eye = stage.frame(&mut camera, FRAME, Motion::default());
        for _ in 0..400 {
            eye = stage.frame(&mut camera, FRAME, Motion::default());
        }
        assert_eq!(camera.mode(), mode);
        assert!(
            stage.is_free(&camera, eye, 0.35),
            "{mode:?}: {}",
            eye.height_m
        );
    }
}

#[test]
fn without_buildings_the_camera_is_as_before() {
    let mut stage = Stage::new(&[block(30.0, -10.0, 5.0, 10.0, 20.0)]);
    stage.shown.buildings = false;
    let mut camera = standing(0.0, 0.0, 1.8, 0.0);
    camera.land();
    let mut eye = stage.frame(&mut camera, FRAME, Motion::default());
    for _ in 0..300 {
        eye = stage.frame(&mut camera, FRAME, forward(true));
    }
    assert!(north_of_start(eye) > 40.0, "{}", north_of_start(eye));
}
