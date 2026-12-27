use earth_core::geodesy::Geodetic;
use earth_core::search::{Found, FoundKind};
use earth_core::solar::{Body, SolarSystem};

use super::{Camera, CameraMode, MIN_EARTH_RANGE_M, View};
use crate::helicopter::{DEFAULT_SPEED_KM_H, HEIGHTS_M, Helicopter};
use crate::walker::{EYE_HEIGHT_M, Walker};

const METRES_PER_DEGREE: f64 = 111_320.0;
const STANDING_DISTANCE_M: f64 = 30.0;
const FARTHEST_LATITUDE_DEG: f64 = 89.9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sight {
    pub latitude: f64,
    pub longitude: f64,
    pub distance_m: f64,
    pub tilt_deg: f64,
}

impl Sight {
    pub fn of(found: &Found) -> Self {
        let (distance_m, tilt_deg) = match found.kind {
            FoundKind::Continent | FoundKind::Ocean => (6.0e6, 0.0),
            FoundKind::Country => (1.8e6, 15.0),
            FoundKind::Sea => (1.2e6, 15.0),
            FoundKind::State | FoundKind::Territory => (7.0e5, 25.0),
            FoundKind::City => (city_distance_m(found.population), 55.0),
            FoundKind::Island | FoundKind::Bay => (25_000.0, 50.0),
            FoundKind::Peak => (9_000.0, 65.0),
            FoundKind::Locality | FoundKind::Station => (3_000.0, 55.0),
            FoundKind::Neighbourhood | FoundKind::Village => (2_500.0, 55.0),
            FoundKind::Park => (6_000.0, 55.0),
            FoundKind::Airport => (5_000.0, 55.0),
            FoundKind::Beach => (1_200.0, 65.0),
            FoundKind::Landmark(_) => (350.0, 50.0),
        };
        Self {
            latitude: found.latitude,
            longitude: found.longitude,
            distance_m,
            tilt_deg,
        }
    }
}

fn city_distance_m(population: u64) -> f64 {
    match population {
        5_000_000.. => 45_000.0,
        1_000_000.. => 30_000.0,
        300_000.. => 18_000.0,
        50_000.. => 10_000.0,
        _ => 5_000.0,
    }
}

impl Camera {
    pub fn fly_to_sight(
        &mut self,
        sight: Sight,
        mode: CameraMode,
        helicopter_speed: Option<f64>,
        system: &SolarSystem,
    ) {
        let (sin_tilt, cos_tilt) = sight.tilt_deg.to_radians().sin_cos();
        let (height, back) = match mode {
            CameraMode::Orbit => {
                let to = View {
                    body: Body::Earth,
                    latitude: sight.latitude,
                    longitude: sight.longitude,
                    heading: 0.0,
                    tilt: sight.tilt_deg,
                    range: sight.distance_m,
                };
                self.fly(to, None, system);
                return;
            }
            CameraMode::Free => (sight.distance_m * cos_tilt, sight.distance_m * sin_tilt),
            CameraMode::Ground => (EYE_HEIGHT_M, STANDING_DISTANCE_M),
            CameraMode::Helicopter => {
                let height = (sight.distance_m * cos_tilt).min(*HEIGHTS_M.end());
                (height, height * sin_tilt / cos_tilt)
            }
        };
        let latitude = (sight.latitude - back / METRES_PER_DEGREE)
            .clamp(-FARTHEST_LATITUDE_DEG, FARTHEST_LATITUDE_DEG);
        let eye = Geodetic::new(latitude, sight.longitude, height);
        let mut landing = Walker::new(eye, 0.0, sight.tilt_deg - 90.0);
        landing.height_above_surface = Some(height);
        landing.target_pitch = Some(sight.tilt_deg - 90.0);
        if mode == CameraMode::Ground {
            landing.land();
        }
        if mode == CameraMode::Helicopter {
            let speed = helicopter_speed.map_or(DEFAULT_SPEED_KM_H, |speed| speed * 3.6);
            let mut helicopter = Helicopter::new(height, speed);
            helicopter.is_moving = false;
            landing.helicopter = Some(helicopter);
        }
        self.fly_and_land(landing, height.max(MIN_EARTH_RANGE_M), system);
    }
}

#[cfg(test)]
mod tests;
