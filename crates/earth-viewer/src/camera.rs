mod map;

use std::f64::consts::PI;

use earth_core::geodesy::{Geodetic, intersect_ellipsoid, wrap_longitude};
use earth_core::solar::{ASTRONOMICAL_UNIT_M, Body, SolarSystem};
use glam::{DMat3, DVec3};

use crate::helicopter::{DEFAULT_HEIGHT_M, DEFAULT_SPEED_KM_H, Helicopter, STARTING_PITCH_DEG};
use crate::places::{EyeHeight, Place};
use crate::walker::{Motion, Walker};
use crate::zoom_path::ZoomPath;
pub use map::{Scene, Viewport};

pub const VERTICAL_FOV: f64 = PI / 4.0;
pub const MIN_CLEARANCE_M: f64 = 1.8;
pub const DEFAULT_EARTH_ALTITUDE_M: f64 = 2.0e7;
pub const LOW_ORBIT_TOP_M: f64 = 2.0e6;
const STILL_AMONG_STARS_ABOVE_M: f64 = 6.0e6;
const MIN_EARTH_RANGE_M: f64 = 20.0;
const NADIR_PITCH_DEG: f64 = -89.0;
const MIN_BODY_RANGE_IN_RADII: f64 = 0.2;
const BODY_CLEARANCE_IN_RADII: f64 = 0.02;
const ARRIVAL_RANGE_IN_RADII: f64 = 3.0;
const SATURN_ARRIVAL_RANGE_IN_RADII: f64 = 6.5;
const ARRIVAL_SUN_OFFSET_DEG: f64 = 35.0;
const ARRIVAL_LATITUDE_DEG: f64 = 15.0;
const SYSTEM_RANGE_M: f64 = 78.0 * ASTRONOMICAL_UNIT_M;
const SYSTEM_VIEW_LEAN: f64 = 0.45;
const MAX_RANGE_M: f64 = 1.5e13;
const MAX_TILT_DEG: f64 = 85.0;
const ZOOM_PER_NOTCH: f64 = 1.25;
const ZOOM_RESPONSE: f64 = 9.0;
const GROUND_RESPONSE: f64 = 5.0;
const FLIGHT_SECONDS_PER_LENGTH: f64 = 0.28;
const MIN_FLIGHT_SECONDS: f64 = 1.5;
const MAX_FLIGHT_SECONDS: f64 = 6.0;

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
}

#[derive(Clone)]
pub struct Camera {
    walker: Option<Walker>,
    view: View,
    target_range: f64,
    ground: Option<f64>,
    held_altitude: Option<f64>,
    earth_focus: (f64, f64),
    flight: Option<Flight>,
    map: map::State,
}

#[derive(Clone)]
struct Flight {
    from: View,
    from_offset: DVec3,
    to: View,
    path: ZoomPath,
    seconds: f64,
    progress: f64,
    altitude: Option<f64>,
    landing: Option<Walker>,
}

#[derive(Clone, Copy)]
pub struct Pose {
    pub eye: DVec3,
    pub forward: DVec3,
    pub right: DVec3,
    pub up: DVec3,
    pub geodetic: Geodetic,
}

impl Pose {
    pub fn turned_west(self, degrees: f64) -> Self {
        let turn = westward_turn(degrees);
        let longitude = wrap_longitude(self.geodetic.longitude_deg - degrees);
        Self {
            eye: turn * self.eye,
            forward: turn * self.forward,
            right: turn * self.right,
            up: turn * self.up,
            geodetic: Geodetic {
                longitude_deg: longitude,
                ..self.geodetic
            },
        }
    }
}

pub fn stillness_among_stars(altitude_m: f64) -> f64 {
    let t = ((altitude_m - LOW_ORBIT_TOP_M) / (STILL_AMONG_STARS_ABOVE_M - LOW_ORBIT_TOP_M))
        .clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn westward_turn(degrees: f64) -> DMat3 {
    DMat3::from_rotation_z(-degrees.to_radians())
}

impl Camera {
    pub fn new(latitude: f64, longitude: f64, altitude: f64, tilt: f64, heading: f64) -> Self {
        let mut camera = Self {
            walker: None,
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
            None => CameraMode::Orbit,
            Some(walker) if walker.helicopter.is_some() => CameraMode::Helicopter,
            Some(walker) if walker.is_grounded => CameraMode::Ground,
            Some(_) => CameraMode::Free,
        }
    }

    pub fn walking_speed(&self, surface: f64) -> Option<f64> {
        self.walker.map(|walker| walker.speed(surface))
    }

    pub fn enter_mode(&mut self, mode: CameraMode, pose: &Pose, ground: f64) {
        match mode {
            CameraMode::Orbit => self.enter_orbit(pose, ground),
            CameraMode::Free => self.enter_free(pose),
            CameraMode::Ground => {
                self.enter_free(pose);
                self.land();
            }
            CameraMode::Helicopter => {
                self.enter_free(pose);
                self.take_off(Helicopter::new(DEFAULT_HEIGHT_M, DEFAULT_SPEED_KM_H));
                self.look_ahead();
            }
        }
    }

    pub fn place_walker(&mut self, eye: Geodetic, heading: f64, pitch: f64) {
        self.walker = Some(Walker::new(eye, heading, pitch));
    }

    pub fn walker_view(&self) -> Option<(Geodetic, f64, f64)> {
        self.walker.map(|walker| {
            let eye = Geodetic::new(walker.latitude, walker.longitude, walker.height);
            (eye, walker.heading, walker.pitch)
        })
    }

    pub fn land(&mut self) {
        if let Some(walker) = &mut self.walker {
            walker.land();
        }
    }

    pub fn take_off(&mut self, helicopter: Helicopter) {
        if let Some(walker) = &mut self.walker {
            walker.helicopter = Some(helicopter);
        }
    }

    pub fn look_ahead(&mut self) {
        if let Some(walker) = &mut self.walker {
            walker.target_pitch = Some(STARTING_PITCH_DEG);
        }
    }

    pub fn helicopter(&self) -> Option<Helicopter> {
        self.walker?.helicopter
    }

    pub fn toggle_helicopter_motion(&mut self) {
        if let Some(helicopter) = self
            .walker
            .as_mut()
            .and_then(|walker| walker.helicopter.as_mut())
        {
            helicopter.is_moving = !helicopter.is_moving;
        }
    }

    pub fn flying_walker(&self) -> Option<Walker> {
        self.walker.filter(|walker| walker.helicopter.is_some())
    }

    pub fn follow(&mut self, walker: Walker) {
        self.earth_focus = (walker.latitude, walker.longitude);
        self.walker = Some(walker);
    }

    fn enter_free(&mut self, pose: &Pose) {
        self.flight = None;
        self.map = map::State::default();
        self.walker = Some(Walker::from_pose(pose));
    }

    fn enter_orbit(&mut self, pose: &Pose, ground: f64) {
        if self.walker.take().is_none() {
            return;
        }
        self.map = map::State::default();
        self.held_altitude = None;
        self.ground = Some(ground);
        let hit = intersect_ellipsoid(pose.eye, pose.forward, ground)
            .filter(|(near, _)| *near > MIN_EARTH_RANGE_M);
        let aimed = hit.map(|(range, _)| {
            let focus = Geodetic::from_ecef(pose.eye + pose.forward * range);
            let frame = focus.enu_frame();
            let vertical = -pose.forward.dot(frame.up);
            let ahead = if vertical > 0.999 {
                pose.up
            } else {
                pose.forward
            };
            View {
                body: Body::Earth,
                latitude: focus.latitude_deg,
                longitude: focus.longitude_deg,
                heading: ahead
                    .dot(frame.east)
                    .atan2(ahead.dot(frame.north))
                    .to_degrees()
                    .rem_euclid(360.0),
                tilt: vertical.clamp(-1.0, 1.0).acos().to_degrees(),
                range,
            }
        });
        self.view = aimed
            .filter(|view| view.tilt <= MAX_TILT_DEG)
            .unwrap_or(View {
                body: Body::Earth,
                latitude: pose.geodetic.latitude_deg,
                longitude: pose.geodetic.longitude_deg,
                heading: 0.0,
                tilt: 0.0,
                range: (pose.geodetic.height_m - ground).max(MIN_EARTH_RANGE_M),
            });
        self.target_range = self.view.range;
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

    pub fn zoom(&mut self, notches: f64) {
        if let Some(walker) = &mut self.walker {
            walker.adjust_speed(notches);
            return;
        }
        if self.is_travelling() {
            return;
        }
        self.release();
        let minimum = match self.view.body {
            Body::Earth => MIN_EARTH_RANGE_M,
            body => body.mean_radius_m() * MIN_BODY_RANGE_IN_RADII,
        };
        self.target_range =
            (self.target_range * ZOOM_PER_NOTCH.powf(-notches)).clamp(minimum, MAX_RANGE_M);
    }

    pub fn drag(&mut self, right_pixels: f64, down_pixels: f64, viewport_height: f64) {
        if let Some(walker) = &mut self.walker {
            walker.look(-right_pixels, -down_pixels);
            return;
        }
        if self.is_travelling() {
            return;
        }
        self.release();
        let view = &mut self.view;
        let metres_per_pixel = 2.0 * (VERTICAL_FOV / 2.0).tan() * view.range / viewport_height;
        let degrees = (metres_per_pixel / view.body.mean_radius_m())
            .to_degrees()
            .min(180.0 / viewport_height);
        let (sin, cos) = view.heading.to_radians().sin_cos();
        let north = down_pixels * cos + right_pixels * sin;
        let east = down_pixels * sin - right_pixels * cos;
        view.latitude = (view.latitude + north * degrees).clamp(-90.0, 90.0);
        let shrink = view.latitude.to_radians().cos().max(0.05);
        view.longitude = wrap_longitude(view.longitude + east * degrees / shrink);
    }

    pub fn rotate(&mut self, right_pixels: f64, down_pixels: f64) {
        if let Some(walker) = &mut self.walker {
            walker.look(-right_pixels, -down_pixels);
            return;
        }
        if self.is_travelling() {
            return;
        }
        self.release();
        let view = &mut self.view;
        view.heading = (view.heading + right_pixels * 0.3).rem_euclid(360.0);
        view.tilt = (view.tilt - down_pixels * 0.3).clamp(0.0, MAX_TILT_DEG);
    }

    pub fn turn(&mut self, right_degrees: f64, up_degrees: f64) {
        if let Some(walker) = &mut self.walker {
            walker.turn(right_degrees, up_degrees);
            return;
        }
        if self.is_travelling() {
            return;
        }
        self.release();
        let view = &mut self.view;
        view.heading = (view.heading + right_degrees).rem_euclid(360.0);
        view.tilt = (view.tilt + up_degrees).clamp(0.0, MAX_TILT_DEG);
    }

    pub fn stand_at(&mut self, place: &Place) {
        let (height, offset) = match place.height {
            EyeHeight::AboveSurface(offset) => (offset, Some(offset)),
            EyeHeight::AboveSeaLevel(height) => (height, None),
        };
        let eye = Geodetic::new(place.latitude, place.longitude, height);
        let mut walker = Walker::new(eye, place.heading(), place.pitch);
        walker.height_above_surface = offset;
        self.flight = None;
        self.map = map::State::default();
        self.follow(walker);
    }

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

    fn fly_and_land(&mut self, landing: Walker, range: f64, system: &SolarSystem) {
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

    pub fn pose(&self, system: &SolarSystem, height_below: impl Fn(f64, f64) -> f64) -> Pose {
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
        let below = height_below(pose.geodetic.latitude_deg, pose.geodetic.longitude_deg);
        let floor = below + MIN_CLEARANCE_M;
        if pose.geodetic.height_m < floor {
            pose.geodetic.height_m = floor;
            pose.eye = pose.geodetic.to_ecef();
        }
        pose
    }

    fn is_travelling(&self) -> bool {
        self.flight.as_ref().is_some_and(Flight::is_between_bodies)
    }

    fn fly(&mut self, to: View, altitude: Option<f64>, system: &SolarSystem) {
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

    fn origin(&self, system: &SolarSystem) -> DVec3 {
        let destination = self.surface(self.view, system);
        match &self.flight {
            Some(flight) if flight.is_between_bodies() => {
                let start = system.position(flight.from.body) + flight.from_offset;
                start.lerp(destination, flight.path.at(flight.eased()).0)
            }
            _ => destination,
        }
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

impl View {
    fn up(self) -> DVec3 {
        Geodetic::new(self.latitude, self.longitude, 0.0).up()
    }

    fn pose_from(self, origin: DVec3) -> Pose {
        let frame = Geodetic::new(self.latitude, self.longitude, 0.0).enu_frame();
        let (sin_heading, cos_heading) = self.heading.to_radians().sin_cos();
        let (sin_tilt, cos_tilt) = self.tilt.to_radians().sin_cos();
        let ahead = frame.north * cos_heading + frame.east * sin_heading;
        let back = frame.up * cos_tilt - ahead * sin_tilt;
        let up = ahead * cos_tilt + frame.up * sin_tilt;
        let eye = origin + back * self.range;
        Pose {
            eye,
            forward: -back,
            right: up.cross(back),
            up,
            geodetic: Geodetic::from_ecef(eye),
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

    fn view(&self) -> View {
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

#[cfg(test)]
mod tests {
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
        camera.enter_mode(CameraMode::Ground, &orbit, 0.0);
        for _ in 0..200 {
            camera.update(0.05, 0.0, 0.0, Motion::default());
        }
        let ground = camera.pose(&system, |_, _| 0.0);
        assert!((ground.geodetic.latitude_deg - before.geodetic.latitude_deg).abs() < 1e-9);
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
}
