use earth_core::geodesy::Geodetic;
use winit::event::MouseButton;

use crate::camera::{Camera, CameraMode, Viewport};
use crate::clock::Clock;
use crate::loader::TerrainFolders;
use crate::viewer::Viewer;

fn viewer(mode: CameraMode) -> Viewer {
    let empty = std::env::temp_dir().join(format!("earth-navigation-{}", std::process::id()));
    std::fs::create_dir_all(&empty).unwrap();
    let folders = TerrainFolders {
        global: empty.join("terrain"),
        regions: empty.join("regions"),
    };
    let mut camera = Camera::new(-8.0, -35.0, 2_000.0, 30.0, 0.0);
    if mode != CameraMode::Orbit {
        camera.place_walker(Geodetic::new(-8.0, -35.0, 2_000.0), 0.0, -60.0);
    }
    if mode == CameraMode::Ground {
        camera.land();
    }
    let mut viewer = Viewer::new(folders, camera, Clock::live(), 1.0).unwrap();
    viewer.viewport = Viewport {
        width: 1280.0,
        height: 800.0,
    };
    viewer.cursor = (640.0, 400.0);
    viewer
}

fn drag(viewer: &mut Viewer, button: MouseButton, dx: f64, dy: f64) {
    assert!(viewer.start_drag(button));
    viewer.cursor = (viewer.cursor.0 + dx, viewer.cursor.1 + dy);
    viewer.drag_by(dx, dy);
    viewer.end_drag(false);
}

fn view(viewer: &Viewer) -> (f64, f64, f64, f64, f64) {
    let (eye, heading, pitch) = viewer.camera.walker_view().unwrap();
    (
        eye.latitude_deg,
        eye.longitude_deg,
        eye.height_m,
        heading,
        pitch,
    )
}

#[test]
fn left_drag_moves_the_map_and_the_other_drags_swing_it() {
    let mut viewer = viewer(CameraMode::Free);
    let before = view(&viewer);
    drag(&mut viewer, MouseButton::Left, 100.0, 0.0);
    let after = view(&viewer);
    assert!(after.1 < before.1 && (after.3, after.4) == (before.3, before.4));
    for (button, control) in [
        (MouseButton::Right, false),
        (MouseButton::Middle, false),
        (MouseButton::Left, true),
    ] {
        viewer.keys.control = control;
        let before = view(&viewer);
        drag(&mut viewer, button, 30.0, 0.0);
        let turned = view(&viewer).3 - before.3;
        assert!((turned - 9.0).abs() < 0.1, "{turned}");
    }
}

#[test]
fn inverted_mouse_moves_the_map_the_other_way() {
    let mut viewer = viewer(CameraMode::Free);
    viewer.inverts_mouse = true;
    drag(&mut viewer, MouseButton::Left, 100.0, 0.0);
    assert!(view(&viewer).1 > -35.0);
}

#[test]
fn wheel_and_keys_zoom_and_move_in_free_flight() {
    let mut viewer = viewer(CameraMode::Free);
    let speed = viewer.camera.walking_speed(0.0).unwrap() / view(&viewer).2;
    viewer.wheel(1.0);
    assert!(viewer.camera.is_animating());
    for _ in 0..200 {
        viewer.change_camera(|camera, scene| camera.animate(1.0 / 60.0, scene));
    }
    let height = view(&viewer).2;
    assert!((height - 1_600.0).abs() < 5.0, "{height}");
    assert!((viewer.camera.walking_speed(0.0).unwrap() / height - speed).abs() < 1.0e-9);
    let before = view(&viewer);
    viewer.keys.turn_up = true;
    viewer.steer_with_arrows(0.1);
    assert!(view(&viewer).0 > before.0 && view(&viewer).3 == before.3);
    viewer.keys.turn_up = false;
    viewer.keys.turn_right = true;
    viewer.keys.fast = true;
    viewer.steer_with_arrows(0.1);
    assert!((view(&viewer).3 - 6.0).abs() < 0.1);
}

#[test]
fn double_click_and_plus_zoom_one_step() {
    let mut viewer = viewer(CameraMode::Free);
    for (act, expected) in [(0, 1_000.0), (1, 2_000.0), (2, 1_000.0)] {
        match act {
            0 => viewer.double_click(MouseButton::Left),
            1 => viewer.double_click(MouseButton::Right),
            _ => viewer.zoom_at_centre(1.0),
        }
        for _ in 0..200 {
            viewer.change_camera(|camera, scene| camera.animate(1.0 / 60.0, scene));
        }
        let height = view(&viewer).2;
        assert!((height / expected - 1.0).abs() < 0.01, "{height}");
    }
}

#[test]
fn ground_stays_first_person() {
    let mut viewer = viewer(CameraMode::Ground);
    let before = view(&viewer);
    let speed = viewer.camera.walking_speed(0.0).unwrap();
    drag(&mut viewer, MouseButton::Left, 100.0, 0.0);
    assert_eq!(view(&viewer).3, 345.0);
    assert!(!viewer.start_drag(MouseButton::Middle));
    viewer.wheel(1.0);
    viewer.double_click(MouseButton::Left);
    viewer.zoom_at_centre(1.0);
    assert!(!viewer.camera.is_animating());
    assert!(viewer.camera.walking_speed(0.0).unwrap() > speed);
    viewer.keys.turn_right = true;
    viewer.steer_with_arrows(0.1);
    assert!((view(&viewer).3 - 351.0).abs() < 1.0e-9);
    assert_eq!((view(&viewer).0, view(&viewer).1), (before.0, before.1));
}

#[test]
fn the_mouse_turns_the_view_without_moving_the_eye() {
    for mode in [CameraMode::Free, CameraMode::Ground] {
        let mut viewer = viewer(mode);
        let before = view(&viewer);
        viewer.look_around(100.0, -50.0);
        let after = view(&viewer);
        assert_eq!((before.0, before.1, before.2), (after.0, after.1, after.2));
        assert!((after.3 - before.3 - 10.0).abs() < 1e-9, "{}", after.3);
        assert!((after.4 - before.4 - 5.0).abs() < 1e-9, "{}", after.4);
    }
}

#[test]
fn the_mouse_stays_free_in_orbit_and_with_the_menu_open() {
    assert!(!viewer(CameraMode::Orbit).can_look_around());
    let mut walking = viewer(CameraMode::Ground);
    assert!(walking.can_look_around());
    walking.open_main_menu();
    assert!(!walking.can_look_around());
}
