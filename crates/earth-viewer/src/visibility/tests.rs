use earth_core::geodesy::Geodetic;

use super::*;
use crate::layers::shadows::Cascade;

fn looking_north() -> Pose {
    let geodetic = Geodetic::new(-8.0638, -34.8692, 40.0);
    let frame = geodetic.enu_frame();
    Pose {
        eye: geodetic.to_ecef(),
        forward: frame.north,
        up: frame.up,
        right: frame.east,
        geodetic,
    }
}

#[test]
fn what_is_behind_is_not_shown() {
    let pose = looking_north();
    let sight = Sight::view(&pose, 16.0 / 9.0, 1.0);
    assert!(sight.shows_sphere(pose.eye + pose.forward * 300.0, 10.0));
    assert!(!sight.shows_sphere(pose.eye - pose.forward * 300.0, 10.0));
    assert!(sight.shows_sphere(pose.eye - pose.forward * 5.0, 10.0));
}

#[test]
fn a_caster_behind_is_kept_only_when_its_shadow_comes_forward() {
    let pose = looking_north();
    let frame = pose.geodetic.enu_frame();
    let view = Sight::view(&pose, 16.0 / 9.0, 1.0);
    let behind = pose.eye - pose.forward * 200.0;
    let casts = |toward_light: DVec3| {
        let cascade = Cascade::around(pose.eye, 1_000.0, toward_light);
        view.shadow(&pose, 16.0 / 9.0, cascade, toward_light)
            .shows_sphere(behind, 10.0)
    };
    assert!(casts((frame.up * 0.1 - frame.north).normalize()));
    assert!(!casts((frame.up + frame.north * 0.2).normalize()));
}
