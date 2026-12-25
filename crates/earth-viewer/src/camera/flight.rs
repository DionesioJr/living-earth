use earth_core::geodesy::{Geodetic, wrap_longitude};
use earth_core::solar::{ASTRONOMICAL_UNIT_M, Body, SolarSystem};
use glam::DVec3;

use super::{Camera, DEFAULT_EARTH_ALTITUDE_M, MIN_EARTH_RANGE_M, View, map};
use crate::helicopter::{DEFAULT_HEIGHT_M, Helicopter, STARTING_PITCH_DEG};
use crate::places::{EyeHeight, Place};
use crate::walker::Walker;
use crate::zoom_path::ZoomPath;

const NADIR_PITCH_DEG: f64 = -89.0;
const ARRIVAL_RANGE_IN_RADII: f64 = 3.0;
const SATURN_ARRIVAL_RANGE_IN_RADII: f64 = 6.5;
const ARRIVAL_SUN_OFFSET_DEG: f64 = 35.0;
const ARRIVAL_LATITUDE_DEG: f64 = 15.0;
const SYSTEM_RANGE_M: f64 = 78.0 * ASTRONOMICAL_UNIT_M;
const SYSTEM_VIEW_LEAN: f64 = 0.45;
const FLIGHT_SECONDS_PER_LENGTH: f64 = 0.28;
const MIN_FLIGHT_SECONDS: f64 = 1.5;
const MAX_FLIGHT_SECONDS: f64 = 6.0;

#[derive(Clone)]
pub(super) struct Flight {
    pub(super) from: View,
    pub(super) from_offset: DVec3,
    pub(super) to: View,
    path: ZoomPath,
    pub(super) seconds: f64,
    pub(super) progress: f64,
    pub(super) altitude: Option<f64>,
    pub(super) landing: Option<Walker>,
}

impl Camera {
    pub fn fly_to_coordinates(
        &mut self,
        latitude: f64,
        longitude: f64,
        altitude: Option<f64>,
        system: &SolarSystem,
    ) {
        let on_earth = self.view.body == Body::Earth && !self.is_travelling();
        let altitude = altitude.or((!on_earth).then_some(DEFAULT_EARTH_ALTITUDE_M));
        let mut to = View {
            body: Body::Earth,
            latitude,
            longitude,
            heading: self.view.heading,
            tilt: self.view.tilt,
            range: self.view.range,
        };
        if !on_earth {
            (to.heading, to.tilt) = (0.0, 0.0);
        }
        if let Some(altitude) = altitude {
            to.range = self.range_for_altitude(to, altitude);
        }
        self.fly(to, altitude, system);
    }

    pub fn fly_to_place(&mut self, place: &Place, system: &SolarSystem) {
        let (range, height, offset) = match place.height {
            EyeHeight::AboveSurface(offset) => (offset, offset, Some(offset)),
            EyeHeight::AboveSeaLevel(height) => (MIN_EARTH_RANGE_M, height, None),
        };
        let eye = Geodetic::new(place.latitude, place.longitude, height);
        let mut landing = Walker::new(eye, place.heading(), NADIR_PITCH_DEG);
        landing.height_above_surface = offset;
        landing.target_pitch = Some(place.pitch);
        self.fly_and_land(landing, range, system);
    }

    pub fn fly_to_tour(&mut self, system: &SolarSystem) {
        let (latitude, longitude, heading) = Helicopter::tour_start();
        let eye = Geodetic::new(latitude, longitude, DEFAULT_HEIGHT_M);
        let mut landing = Walker::new(eye, heading, NADIR_PITCH_DEG);
        landing.target_pitch = Some(STARTING_PITCH_DEG);
        landing.helicopter = Some(Helicopter::touring());
        self.fly_and_land(landing, DEFAULT_HEIGHT_M, system);
    }

    pub(super) fn fly_and_land(&mut self, landing: Walker, range: f64, system: &SolarSystem) {
        let to = View {
            body: Body::Earth,
            latitude: landing.latitude,
            longitude: landing.longitude,
            heading: landing.heading,
            tilt: 0.0,
            range,
        };
        self.fly(to, None, system);
        if let Some(flight) = &mut self.flight {
            flight.landing = Some(landing);
        }
    }

    pub fn fly_to_body(&mut self, body: Body, system: &SolarSystem) {
        if body == Body::Earth {
            let (latitude, longitude) = self.earth_focus;
            self.fly_to_coordinates(latitude, longitude, Some(DEFAULT_EARTH_ALTITUDE_M), system);
            return;
        }
        let to_sun = Geodetic::from_direction(system.position(Body::Sun) - system.position(body));
        let radii = match body {
            Body::Saturn => SATURN_ARRIVAL_RANGE_IN_RADII,
            _ => ARRIVAL_RANGE_IN_RADII,
        };
        let to = View {
            body,
            latitude: ARRIVAL_LATITUDE_DEG,
            longitude: wrap_longitude(to_sun.longitude_deg + ARRIVAL_SUN_OFFSET_DEG),
            heading: 0.0,
            tilt: 0.0,
            range: body.mean_radius_m() * radii,
        };
        self.fly(to, None, system);
    }

    pub fn fly_to_system(&mut self, system: &SolarSystem) {
        let north = system.ecliptic_north;
        let direction =
            Geodetic::from_direction(north + north.any_orthonormal_vector() * SYSTEM_VIEW_LEAN);
        let to = View {
            body: Body::Sun,
            latitude: direction.latitude_deg,
            longitude: direction.longitude_deg,
            heading: 0.0,
            tilt: 0.0,
            range: SYSTEM_RANGE_M,
        };
        self.fly(to, None, system);
    }

    pub fn finish_flight(&mut self) {
        if let Some(flight) = &mut self.flight {
            flight.progress = 1.0;
        }
    }

    pub(super) fn is_travelling(&self) -> bool {
        self.flight.as_ref().is_some_and(Flight::is_between_bodies)
    }

    pub(super) fn fly(&mut self, to: View, altitude: Option<f64>, system: &SolarSystem) {
        let from = self.view;
        let from_origin = self.origin(system);
        let to_origin = self.surface(to, system);
        let distance = if from.body == to.body && !self.is_travelling() {
            from.up().angle_between(to.up()) * to.body.mean_radius_m()
        } else {
            from_origin.distance(to_origin)
        };
        let from = if self.is_travelling() || from.body != to.body {
            from
        } else {
            View {
                longitude: to.longitude - wrap_longitude(to.longitude - from.longitude),
                ..from
            }
        };
        let path = ZoomPath::new(distance, from.range, to.range);
        self.held_altitude = None;
        self.map = map::State::default();
        self.flight = Some(Flight {
            from,
            from_offset: if self.is_travelling() || from.body != to.body {
                from_origin - system.position(from.body)
            } else {
                DVec3::ZERO
            },
            to,
            seconds: (path.length * FLIGHT_SECONDS_PER_LENGTH)
                .clamp(MIN_FLIGHT_SECONDS, MAX_FLIGHT_SECONDS),
            path,
            progress: 0.0,
            altitude,
            landing: None,
        });
        self.view.body = to.body;
    }

    fn surface(&self, view: View, system: &SolarSystem) -> DVec3 {
        match view.body {
            Body::Earth => {
                let ground = self.ground.unwrap_or(0.0);
                Geodetic::new(view.latitude, view.longitude, ground).to_ecef()
            }
            body => system.position(body) + view.up() * body.mean_radius_m(),
        }
    }

    pub(super) fn origin(&self, system: &SolarSystem) -> DVec3 {
        let destination = self.surface(self.view, system);
        match &self.flight {
            Some(flight) if flight.is_between_bodies() => {
                let start = system.position(flight.from.body) + flight.from_offset;
                start.lerp(destination, flight.path.at(flight.eased()).0)
            }
            _ => destination,
        }
    }
}

impl Flight {
    fn is_between_bodies(&self) -> bool {
        self.from.body != self.to.body || self.from_offset != DVec3::ZERO
    }

    fn eased(&self) -> f64 {
        self.progress * self.progress * (3.0 - 2.0 * self.progress)
    }

    pub(super) fn view(&self) -> View {
        let eased = self.eased();
        let (travelled, range) = self.path.at(eased);
        let direction = if self.is_between_bodies() {
            eased
        } else {
            travelled
        };
        let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let turn = |a: f64, b: f64, t: f64| a + wrap_longitude(b - a) * t;
        View {
            body: self.to.body,
            latitude: mix(self.from.latitude, self.to.latitude, direction),
            longitude: wrap_longitude(turn(self.from.longitude, self.to.longitude, direction)),
            heading: turn(self.from.heading, self.to.heading, eased).rem_euclid(360.0),
            tilt: mix(self.from.tilt, self.to.tilt, eased),
            range,
        }
    }
}
