use earth_core::time::{CivilTime, Instant};

use super::*;
use crate::camera::CameraMode;
use crate::walker::Motion;

const VIEWPORT: Viewport = Viewport {
    width: 1280.0,
    height: 800.0,
};
const CENTRE: (f64, f64) = (640.0, 400.0);
const FRAME: f64 = 1.0 / 60.0;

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

fn flat(_: f64, _: f64) -> f64 {
    0.0
}

fn scene(system: &SolarSystem) -> Scene<'_> {
    Scene {
        system,
        floor: &flat,
        surface: &flat,
        viewport: VIEWPORT,
    }
}

fn free(latitude: f64, longitude: f64, height: f64, heading: f64, tilt: f64) -> Camera {
    let mut camera = Camera::new(latitude, longitude, height, 0.0, 0.0);
    camera.place_walker(
        Geodetic::new(latitude, longitude, height),
        heading,
        (tilt - 90.0).max(-89.0),
    );
    camera
}

fn orbit(latitude: f64, longitude: f64, height: f64, heading: f64, tilt: f64) -> Camera {
    Camera::new(latitude, longitude, height, tilt, heading)
}

fn both(latitude: f64, longitude: f64, height: f64, heading: f64, tilt: f64) -> [Camera; 2] {
    [
        free(latitude, longitude, height, heading, tilt),
        orbit(latitude, longitude, height, heading, tilt),
    ]
}

fn pixel_of(camera: &Camera, scene: &Scene, point: Geodetic) -> (f64, f64) {
    let pose = camera.pose_in(scene);
    let offset = point.to_ecef() - pose.eye;
    let focal = VIEWPORT.height / 2.0 / (VERTICAL_FOV / 2.0).tan();
    let depth = offset.dot(pose.forward);
    assert!(depth > 0.0);
    (
        VIEWPORT.width / 2.0 + offset.dot(pose.right) / depth * focal,
        VIEWPORT.height / 2.0 - offset.dot(pose.up) / depth * focal,
    )
}

fn miss(camera: &Camera, scene: &Scene, point: Geodetic, pixel: (f64, f64)) -> f64 {
    let (x, y) = pixel_of(camera, scene, point);
    (x - pixel.0).hypot(y - pixel.1)
}

fn attitude(camera: &Camera) -> (f64, f64, f64) {
    match camera.walker_view() {
        Some((eye, heading, pitch)) => (eye.height_m, heading, pitch),
        None => (camera.view.range, camera.view.heading, camera.view.tilt),
    }
}

#[test]
fn grabbed_point_stays_under_the_pointer() {
    let system = system();
    let scene = scene(&system);
    let mut checked = 0;
    for latitude in [-8.0, 0.0, 55.0, 79.9, 85.0, -88.0] {
        for longitude in [-35.0, 179.999] {
            for heading in [0.0, 90.0, 137.0, 250.0] {
                for (height, tilt) in [
                    (60.0, 0.0),
                    (60.0, 75.0),
                    (2.0e3, 30.0),
                    (2.0e3, 80.0),
                    (1.0e5, 60.0),
                    (3.0e6, 0.0),
                ] {
                    for mut camera in both(latitude, longitude, height, heading, tilt) {
                        let start = (700.0, 600.0);
                        let Some(anchor) = camera.point_under(start, 0.0, &scene) else {
                            continue;
                        };
                        let before = attitude(&camera);
                        camera.start_grab(Some(anchor));
                        let mut pointer = start;
                        for _ in 0..30 {
                            pointer = (pointer.0 - 8.0, pointer.1 - 3.0);
                            camera.grab_to(pointer, (-8.0, -3.0), &scene);
                            let error = miss(&camera, &scene, anchor, pointer);
                            assert!(
                                error < 1.0,
                                "{latitude} {longitude} {heading} {height} {tilt}: {error}"
                            );
                        }
                        let after = attitude(&camera);
                        assert!((after.0 - before.0).abs() < 1.0e-6 * before.0);
                        assert!((after.2 - before.2).abs() < 1.0e-9);
                        if latitude.abs() < 79.0 {
                            assert!((after.1 - before.1).abs() < 1.0e-9);
                        }
                        checked += 1;
                    }
                }
            }
        }
    }
    assert!(checked > 500, "{checked}");
}

#[test]
fn dragging_across_the_antimeridian_and_the_pole_never_jumps() {
    let system = system();
    let scene = scene(&system);
    for (latitude, longitude, heading) in [
        (0.0, 179.99, 90.0),
        (0.0, -179.99, 270.0),
        (89.95, 10.0, 0.0),
        (-89.95, 100.0, 180.0),
    ] {
        for mut camera in both(latitude, longitude, 5_000.0, heading, 30.0) {
            let mut pointer = (640.0, 300.0);
            let anchor = camera.point_under(pointer, 0.0, &scene).unwrap();
            camera.start_grab(Some(anchor));
            let mut previous = camera.pose_in(&scene);
            for _ in 0..200 {
                pointer.1 += 6.0;
                camera.grab_to(pointer, (0.0, 6.0), &scene);
                let pose = camera.pose_in(&scene);
                assert!(pose.eye.distance(previous.eye) < 200.0, "{latitude}");
                assert!(pose.forward.distance(previous.forward) < 0.01, "{latitude}");
                previous = pose;
                if pointer.1 > VIEWPORT.height {
                    break;
                }
            }
            assert!(miss(&camera, &scene, anchor, pointer) < 1.0, "{latitude}");
        }
    }
}

#[test]
fn dragging_above_the_horizon_takes_limited_steps() {
    let system = system();
    let scene = scene(&system);
    for mut camera in both(-8.0, -35.0, 500.0, 40.0, 84.0) {
        let mut pointer = (640.0, 600.0);
        let anchor = camera.point_under(pointer, 0.0, &scene).unwrap();
        camera.start_grab(Some(anchor));
        let mut previous = camera.pose_in(&scene).eye;
        for _ in 0..70 {
            pointer.1 -= 8.0;
            camera.grab_to(pointer, (0.0, -8.0), &scene);
            let eye = camera.pose_in(&scene).eye;
            let step = eye.distance(previous);
            assert!(step < 150.0 * 0.6 * 8.0 * 1.01, "{step}");
            previous = eye;
        }
    }
}

#[test]
fn dragging_the_sky_still_pans_without_turning() {
    let system = system();
    let scene = scene(&system);
    let mut camera = free(0.0, 0.0, 100.0, 0.0, 90.0);
    camera.start_grab(None);
    camera.grab_to((640.0, 110.0), (0.0, 10.0), &scene);
    assert!(camera.focus().0 > 0.0 && camera.focus().0 < 0.001);
    assert_eq!(camera.walker_view().unwrap().1, 0.0);
}

fn settle(camera: &mut Camera, scene: &Scene) {
    for _ in 0..240 {
        camera.animate(FRAME, scene);
        camera.update(FRAME, 0.0, 0.0, Motion::default());
    }
    assert!(!camera.is_animating());
}

#[test]
fn zoom_keeps_the_point_under_the_pointer_and_stays_above_ground() {
    let system = system();
    let scene = scene(&system);
    for latitude in [-8.0, 60.0, 85.0] {
        for heading in [0.0, 137.0] {
            for (height, tilt) in [(2.0e3, 0.0), (2.0e3, 70.0), (5.0e4, 45.0), (3.0e6, 0.0)] {
                for mut camera in both(latitude, 179.999, height, heading, tilt) {
                    let pixel = (900.0, 560.0);
                    let anchor = camera.point_under(pixel, 0.0, &scene).unwrap();
                    let distance = camera.pose_in(&scene).eye.distance(anchor.to_ecef());
                    camera.zoom_at(pixel, Some(anchor), 1.0, &scene);
                    settle(&mut camera, &scene);
                    let nearer = camera.pose_in(&scene).eye.distance(anchor.to_ecef());
                    let ratio = distance / nearer;
                    assert!((ratio - 1.25).abs() < 0.1, "{height} {tilt}: {ratio}");
                    assert!(miss(&camera, &scene, anchor, pixel) < 1.0);
                    for _ in 0..60 {
                        camera.zoom_at(pixel, Some(anchor), 1.0, &scene);
                        for _ in 0..6 {
                            camera.animate(FRAME, &scene);
                            camera.update(FRAME, 0.0, 0.0, Motion::default());
                            let height = camera.pose_in(&scene).geodetic.height_m;
                            assert!(height >= MIN_CLEARANCE_M - 1.0e-6, "{height}");
                            let error = miss(&camera, &scene, anchor, pixel);
                            assert!(error < 1.0, "{latitude} {heading} {tilt}: {error}");
                        }
                    }
                    assert!(camera.pose_in(&scene).geodetic.height_m < 30.0);
                }
            }
        }
    }
}

#[test]
fn zooming_out_from_near_the_ground_keeps_the_point() {
    let system = system();
    let scene = scene(&system);
    for mut camera in both(-8.0, -35.0, 30.0, 10.0, 40.0) {
        let pixel = (500.0, 500.0);
        let anchor = camera.point_under(pixel, 0.0, &scene).unwrap();
        for _ in 0..30 {
            camera.zoom_at(pixel, Some(anchor), -1.0, &scene);
            settle(&mut camera, &scene);
            assert!(miss(&camera, &scene, anchor, pixel) < 1.0);
        }
        assert!(camera.pose_in(&scene).geodetic.height_m > 1.0e4);
    }
}

#[test]
fn wheel_alone_goes_from_space_to_the_ground_without_jumps() {
    let system = system();
    let scene = scene(&system);
    for mut camera in both(-8.0, -35.0, 2.0e7, 0.0, 0.0) {
        let pixel = (660.0, 420.0);
        let mut previous = camera.pose_in(&scene).geodetic.height_m;
        for _ in 0..80 {
            let anchor = camera.point_under(pixel, 0.0, &scene);
            camera.zoom_at(pixel, anchor, 1.0, &scene);
            for _ in 0..30 {
                camera.animate(FRAME, &scene);
                camera.update(FRAME, 0.0, 0.0, Motion::default());
                let height = camera.pose_in(&scene).geodetic.height_m;
                assert!(height <= previous + 1.0e-6, "{previous} {height}");
                assert!(height > previous * 0.9, "{previous} {height}");
                previous = height;
            }
        }
        assert!(previous < MIN_EARTH_RANGE_M + 1.0, "{previous}");
    }
}

#[test]
fn a_camera_under_the_sea_may_zoom_there() {
    let system = system();
    let deep = |_: f64, _: f64| -500.0;
    let sea = |_: f64, _: f64| 0.0;
    let scene = Scene {
        system: &system,
        floor: &deep,
        surface: &sea,
        viewport: VIEWPORT,
    };
    let mut camera = free(0.0, 0.0, -100.0, 0.0, 0.0);
    let anchor = camera.point_under(CENTRE, -500.0, &scene).unwrap();
    camera.zoom_at(CENTRE, Some(anchor), 1.0, &scene);
    settle(&mut camera, &scene);
    let height = camera.pose_in(&scene).geodetic.height_m;
    assert!((height + 180.0).abs() < 1.0, "{height}");
}

#[test]
fn arrows_move_in_the_screen_direction_for_any_heading() {
    let system = system();
    let scene = scene(&system);
    for latitude in [-8.0, 70.0, 85.0] {
        for heading in [0.0, 45.0, 90.0, 180.0, 300.0] {
            for camera in both(latitude, 179.999, 1_000.0, heading, 30.0) {
                let point = camera.point_under(CENTRE, 0.0, &scene).unwrap();
                for (right, forward) in [(0.02, 0.0), (-0.02, 0.0), (0.0, 0.02), (0.0, -0.02)] {
                    let mut moved = camera.clone();
                    moved.pan(right, forward, &scene);
                    let (x, y) = pixel_of(&moved, &scene, point);
                    let (dx, dy) = (x - CENTRE.0, y - CENTRE.1);
                    let (along, across) = if right != 0.0 {
                        (-dx * right.signum(), dy)
                    } else {
                        (dy * forward.signum(), dx)
                    };
                    assert!(
                        along > 5.0,
                        "{latitude} {heading} {right} {forward}: {along}"
                    );
                    assert!(across.abs() < along * 0.05, "{across} {along}");
                }
            }
        }
    }
}

#[test]
fn turning_and_tilting_keep_the_centre_point() {
    let system = system();
    let scene = scene(&system);
    for latitude in [-8.0, 82.0] {
        for (height, tilt) in [(300.0, 40.0), (5.0e4, 0.0), (3.0e6, 20.0)] {
            for mut camera in both(latitude, 179.999, height, 30.0, tilt) {
                let anchor = camera.point_under(CENTRE, 0.0, &scene).unwrap();
                let distance = camera.pose_in(&scene).eye.distance(anchor.to_ecef());
                for (right, up) in [(17.0, 0.0), (0.0, 9.0), (-40.0, -5.0), (3.0, 80.0)] {
                    camera.swing(Some(anchor), right, up, &scene);
                    let error = miss(&camera, &scene, anchor, CENTRE);
                    assert!(error < 1.0, "{latitude} {height} {tilt}: {error}");
                    let now = camera.pose_in(&scene).eye.distance(anchor.to_ecef());
                    assert!((now / distance - 1.0).abs() < 1.0e-3, "{now} {distance}");
                }
            }
        }
    }
}

#[test]
fn inertia_is_short_and_new_input_stops_it() {
    let system = system();
    let scene = scene(&system);
    for mut camera in both(-8.0, -35.0, 1_000.0, 0.0, 30.0) {
        let mut pointer = CENTRE;
        let anchor = camera.point_under(pointer, 0.0, &scene).unwrap();
        camera.start_grab(Some(anchor));
        for _ in 0..10 {
            pointer.0 += 20.0;
            camera.grab_to(pointer, (20.0, 0.0), &scene);
            camera.animate(FRAME, &scene);
        }
        camera.end_grab(true);
        assert!(camera.is_animating());
        let released = camera.focus().1;
        camera.animate(FRAME, &scene);
        assert!(camera.focus().1 < released);
        let mut stopped = camera.clone();
        stopped.stop_motion();
        assert!(!stopped.is_animating());
        for _ in 0..40 {
            camera.animate(FRAME, &scene);
        }
        assert!(!camera.is_animating());
        let rest = camera.focus();
        camera.animate(FRAME, &scene);
        assert_eq!(camera.focus(), rest);
    }
}

#[test]
fn a_press_without_movement_leaves_a_flight_alone() {
    let system = system();
    let scene = scene(&system);
    let mut camera = orbit(0.0, 0.0, 1.0e6, 0.0, 0.0);
    camera.fly_to_coordinates(10.0, 10.0, Some(5_000.0), &system);
    camera.start_grab(camera.point_under(CENTRE, 0.0, &scene));
    camera.end_grab(false);
    for _ in 0..600 {
        camera.update(FRAME, 0.0, 0.0, Motion::default());
    }
    assert!((camera.focus().0 - 10.0).abs() < 1.0e-9);
}

#[test]
fn ground_and_helicopter_keep_wheel_and_drag() {
    let system = system();
    let scene = scene(&system);
    let mut camera = free(0.0, 0.0, 10.0, 90.0, 90.0);
    let pose = camera.pose_in(&scene);
    camera.enter_mode(CameraMode::Ground, &pose, 0.0);
    let speed = camera.walking_speed(0.0).unwrap();
    camera.zoom(1.0);
    assert!((camera.walking_speed(0.0).unwrap() / speed - 1.25).abs() < 1.0e-9);
    camera.drag(100.0, 0.0, 800.0);
    assert!((camera.walker_view().unwrap().1 - 75.0).abs() < 1.0e-9);
}

#[test]
fn a_summit_above_the_camera_can_be_grabbed() {
    let system = system();
    let scene = scene(&system);
    let mut camera = free(-8.0, -35.0, 100.0, 60.0, 89.0);
    let mut pointer = (640.0, 250.0);
    let summit = camera.point_under(pointer, 900.0, &scene).unwrap();
    camera.start_grab(Some(summit));
    for _ in 0..20 {
        pointer.0 += 5.0;
        camera.grab_to(pointer, (5.0, 0.0), &scene);
        assert!(miss(&camera, &scene, summit, pointer) < 1.0);
    }
}
