use earth_core::solar::SolarSystem;
use earth_core::time::{CivilTime, Instant};

use super::*;
use crate::walker::Motion;

const GROUND_M: f64 = 700.0;

fn arrive(mode: CameraMode, sight: Sight) -> (Camera, SolarSystem) {
    let noon = CivilTime {
        year: 2026,
        month: 12,
        day: 25,
        hour: 12,
        minute: 0,
    };
    let system = SolarSystem::at(Instant::from_civil(noon), 0);
    let mut camera = Camera::new(10.0, 20.0, 2.0e7, 0.0, 90.0);
    camera.fly_to_sight(sight, mode, None, &system);
    for _ in 0..1_000 {
        camera.update(0.02, GROUND_M, GROUND_M, Motion::default());
    }
    (camera, system)
}

fn city() -> Sight {
    Sight {
        latitude: -8.05,
        longitude: -34.9,
        distance_m: 10_000.0,
        tilt_deg: 55.0,
    }
}

#[test]
fn every_mode_arrives_above_the_ground_facing_the_place() {
    for mode in [
        CameraMode::Orbit,
        CameraMode::Free,
        CameraMode::Ground,
        CameraMode::Helicopter,
    ] {
        let (camera, system) = arrive(mode, city());
        assert_eq!(camera.mode(), mode);
        let pose = camera.pose(&system, |_, _| GROUND_M);
        assert!(pose.geodetic.height_m > GROUND_M, "{mode:?}");
        assert!(pose.geodetic.latitude_deg < -8.05, "{mode:?}");
        assert!((pose.geodetic.longitude_deg + 34.9).abs() < 1.0e-3);
        let target = Geodetic::new(-8.05, -34.9, GROUND_M).to_ecef();
        let toward = (target - pose.eye).normalize();
        assert!(pose.forward.dot(toward) > 0.99, "{mode:?}");
    }
}
