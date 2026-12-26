mod arrival;
mod collision;
mod controls;
mod flight;
mod map;
mod modes;
mod pose;
mod solids;

use std::f64::consts::PI;

use earth_core::geodesy::{Geodetic, wrap_longitude};
use earth_core::solar::{Body, SolarSystem};
use glam::DVec3;

use crate::car::{CarView, Ride};
use crate::walker::{Motion, Walker};
pub use arrival::Sight;
use flight::Flight;
pub use map::{Scene, Viewport};
use pose::westward_turn;
pub use pose::{Pose, stillness_among_stars};
pub use solids::{SolidSource, Solids};

pub const VERTICAL_FOV: f64 = PI / 4.0;
pub const MIN_CLEARANCE_M: f64 = 1.8;
pub const DEFAULT_EARTH_ALTITUDE_M: f64 = 2.0e7;
pub const LOW_ORBIT_TOP_M: f64 = 2.0e6;
const MIN_EARTH_RANGE_M: f64 = 20.0;
const BODY_CLEARANCE_IN_RADII: f64 = 0.02;
const MAX_RANGE_M: f64 = 1.5e13;
const MAX_TILT_DEG: f64 = 85.0;
const ZOOM_PER_NOTCH: f64 = 1.25;
const ZOOM_RESPONSE: f64 = 9.0;
const GROUND_RESPONSE: f64 = 5.0;

#[derive(Clone, Copy, Debug)]
struct View {
    body: Body,
    latitude: f64,
    longitude: f64,
    heading: f64,
    tilt: f64,
    range: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraMode {
    Orbit,
    Free,
    Ground,
    Helicopter,
    Car,
}

#[derive(Clone)]
pub struct Camera {
    walker: Option<Walker>,
    ride: Option<Ride>,
    car_view: CarView,
    view: View,
    target_range: f64,
    ground: Option<f64>,
    held_altitude: Option<f64>,
    earth_focus: (f64, f64),
    flight: Option<Flight>,
    map: map::State,
    physics: collision::State,
}

impl Camera {
    pub fn new(latitude: f64, longitude: f64, altitude: f64, tilt: f64, heading: f64) -> Self {
        let mut camera = Self {
            walker: None,
            ride: None,
            car_view: CarView::default(),
            view: View {
                body: Body::Earth,
                latitude: latitude.clamp(-90.0, 90.0),
                longitude: wrap_longitude(longitude),
                heading,
                tilt: tilt.clamp(0.0, MAX_TILT_DEG),
                range: altitude,
            },
            target_range: altitude,
            ground: None,
            held_altitude: Some(altitude),
            earth_focus: (latitude, longitude),
            flight: None,
            map: map::State::default(),
            physics: collision::State::default(),
        };
        camera.hold(altitude);
        camera
    }

    pub fn body(&self) -> Body {
        self.view.body
    }

    pub fn focus(&self) -> (f64, f64) {
        self.walker
            .map_or((self.view.latitude, self.view.longitude), |walker| {
                (walker.latitude, walker.longitude)
            })
    }

    pub fn mode(&self) -> CameraMode {
        match self.walker {
            _ if self.ride.is_some() => CameraMode::Car,
            None => CameraMode::Orbit,
            Some(walker) if walker.helicopter.is_some() => CameraMode::Helicopter,
            Some(walker) if walker.is_grounded => CameraMode::Ground,
            Some(_) => CameraMode::Free,
        }
    }

    pub fn walking_speed(&self, surface: f64) -> Option<f64> {
        self.walker
            .filter(|_| self.ride.is_none())
            .map(|walker| walker.speed(surface))
    }

    pub fn update(&mut self, seconds: f64, ground: f64, surface: f64, motion: Motion) {
        if let Some(walker) = &mut self.walker {
            walker.update(seconds, motion, surface);
            self.earth_focus = (walker.latitude, walker.longitude);
            return;
        }
        let previous = self.ground.unwrap_or(ground);
        if !self.map.pins_ground {
            let blend = (-GROUND_RESPONSE * seconds).exp();
            self.ground = Some(ground + (previous - ground) * blend);
        }

        if let Some(mut flight) = self.flight.take() {
            flight.progress = (flight.progress + seconds / flight.seconds).min(1.0);
            self.view = flight.view();
            self.target_range = self.view.range;
            if flight.progress < 1.0 {
                self.flight = Some(flight);
            } else if flight.landing.is_some() {
                self.walker = flight.landing;
                return;
            } else {
                self.held_altitude = flight.altitude;
            }
        } else if let Some(altitude) = self.held_altitude {
            self.hold(altitude);
        } else {
            let blend = 1.0 - (-ZOOM_RESPONSE * seconds).exp();
            self.view.range *= (self.target_range / self.view.range).powf(blend);
        }
        if self.view.body == Body::Earth && !self.is_travelling() {
            self.earth_focus = self.focus();
        }
    }

    pub fn stay_among_stars(&mut self, earth_turn_deg: f64, altitude_m: f64) -> f64 {
        let is_heading_to_earth = self
            .flight
            .as_ref()
            .is_some_and(|flight| flight.to.body == Body::Earth);
        if self.walker.is_some() || is_heading_to_earth || self.map.is_grabbing() {
            return 0.0;
        }
        let turn = earth_turn_deg * stillness_among_stars(altitude_m);
        self.view.longitude = wrap_longitude(self.view.longitude - turn);
        if let Some(flight) = &mut self.flight {
            flight.from.longitude -= turn;
            flight.to.longitude -= turn;
            flight.from_offset = westward_turn(turn) * flight.from_offset;
        }
        turn
    }

    pub fn pose(&self, system: &SolarSystem, height_below: impl Fn(f64, f64) -> f64) -> Pose {
        if let Some(pose) = self.ride.and_then(|ride| ride.pose()) {
            return pose;
        }
        if let Some(walker) = &self.walker {
            return walker.pose(height_below(walker.latitude, walker.longitude));
        }
        let mut pose = self.view.pose_from(self.origin(system));
        for (body, center) in &system.bodies {
            let radius = body.mean_radius_m() * (1.0 + BODY_CLEARANCE_IN_RADII);
            let offset = pose.eye - center;
            if *body != Body::Earth && offset.length() < radius {
                pose.eye = center + offset.normalize_or(DVec3::Z) * radius;
                pose.geodetic = Geodetic::from_ecef(pose.eye);
            }
        }
        if self.physics.lift_m > 0.0 {
            pose.geodetic.height_m += self.physics.lift_m;
            pose.eye = pose.geodetic.to_ecef();
        }
        let below = height_below(pose.geodetic.latitude_deg, pose.geodetic.longitude_deg);
        let floor = below + MIN_CLEARANCE_M;
        if pose.geodetic.height_m < floor {
            pose.geodetic.height_m = floor;
            pose.eye = pose.geodetic.to_ecef();
        }
        pose
    }

    fn hold(&mut self, altitude: f64) {
        self.view.range = self.range_for_altitude(self.view, altitude);
        self.target_range = self.view.range;
    }

    fn range_for_altitude(&self, view: View, altitude: f64) -> f64 {
        let ground = self.ground.unwrap_or(0.0);
        let origin = Geodetic::new(view.latitude, view.longitude, ground).to_ecef();
        let (mut low, mut high) = (MIN_EARTH_RANGE_M.ln(), MAX_RANGE_M.ln());
        for _ in 0..60 {
            let middle = (low + high) / 2.0;
            let candidate = View {
                range: middle.exp(),
                ..view
            };
            if candidate.pose_from(origin).geodetic.height_m < altitude {
                low = middle;
            } else {
                high = middle;
            }
        }
        high.exp()
    }

    fn release(&mut self) {
        self.held_altitude = None;
        if self.flight.take().is_some() {
            self.target_range = self.view.range;
        }
    }
}

#[cfg(test)]
mod tests;
