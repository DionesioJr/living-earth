use earth_core::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M, wrap_longitude};
use glam::DVec3;

use crate::camera::Pose;
use crate::helicopter::{GroundAhead, Helicopter};

pub const EYE_HEIGHT_M: f64 = 1.8;
const MAX_PITCH_DEG: f64 = 89.0;
const MAX_HEIGHT_M: f64 = 5.0e7;
const WALKING_SPEED: f64 = 1.5;
const FLYING_SPEED_PER_METRE: f64 = 0.7;
const MIN_FLYING_HEIGHT_M: f64 = 20.0;
const FAST_FACTOR: f64 = 6.0;
const RUNNING_FACTOR: f64 = 3.0;
const WALKING_STEP_M: f64 = 0.75;
const RUNNING_STEP_M: f64 = 1.5;
const HEAD_RISE_M: f64 = 0.02;
const SWAY_RESPONSE: f64 = 6.0;
const SPEED_PER_NOTCH: f64 = 1.25;
const DEGREES_PER_PIXEL: f64 = 0.15;
const SETTLE_RESPONSE: f64 = 4.0;

#[derive(Clone, Copy, Default)]
pub struct Motion {
    pub forward: f64,
    pub right: f64,
    pub up: f64,
    pub fast: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
    pub latitude: f64,
    pub longitude: f64,
    pub height: f64,
    pub heading: f64,
    pub pitch: f64,
    pub height_above_surface: Option<f64>,
    pub is_grounded: bool,
    pub target_pitch: Option<f64>,
    pub helicopter: Option<Helicopter>,
    speed_factor: f64,
    steps: f64,
    sway: f64,
}

impl Motion {
    fn is_still(self) -> bool {
        (self.forward, self.right, self.up) == (0.0, 0.0, 0.0)
    }
}

impl Walker {
    pub fn new(eye: Geodetic, heading: f64, pitch: f64) -> Self {
        Self {
            latitude: eye.latitude_deg,
            longitude: eye.longitude_deg,
            height: eye.height_m,
            heading,
            pitch: pitch.clamp(-MAX_PITCH_DEG, MAX_PITCH_DEG),
            height_above_surface: None,
            is_grounded: false,
            target_pitch: None,
            helicopter: None,
            speed_factor: 1.0,
            steps: 0.0,
            sway: 0.0,
        }
    }

    pub fn from_pose(pose: &Pose) -> Self {
        let frame = pose.geodetic.enu_frame();
        let vertical = pose.forward.dot(frame.up);
        let ahead = if vertical < -0.99 {
            pose.up
        } else if vertical > 0.99 {
            -pose.up
        } else {
            pose.forward
        };
        let heading = ahead.dot(frame.east).atan2(ahead.dot(frame.north));
        let pitch = vertical.clamp(-1.0, 1.0).asin();
        Self::new(pose.geodetic, heading.to_degrees(), pitch.to_degrees())
    }

    pub fn stand_at(&mut self, latitude: f64, longitude: f64, ground: f64) {
        (self.latitude, self.longitude) = (latitude, longitude);
        self.height = ground + EYE_HEIGHT_M;
    }

    pub fn land(&mut self) {
        self.is_grounded = true;
        self.height_above_surface = Some(EYE_HEIGHT_M);
        self.target_pitch = Some(0.0);
    }

    pub fn speed(&self, surface: f64) -> f64 {
        if let Some(helicopter) = self.helicopter {
            return helicopter.speed_m_s;
        }
        let base = if self.is_grounded {
            WALKING_SPEED
        } else {
            (self.height - surface).abs().max(MIN_FLYING_HEIGHT_M) * FLYING_SPEED_PER_METRE
        };
        base * self.speed_factor
    }

    pub fn adjust_speed(&mut self, notches: f64) {
        if let Some(helicopter) = &mut self.helicopter {
            helicopter.adjust_speed(SPEED_PER_NOTCH.powf(notches));
            return;
        }
        self.speed_factor =
            (self.speed_factor * SPEED_PER_NOTCH.powf(notches)).clamp(0.02, 2_000.0);
    }

    pub fn look(&mut self, right_pixels: f64, down_pixels: f64) {
        self.turn(
            right_pixels * DEGREES_PER_PIXEL,
            -down_pixels * DEGREES_PER_PIXEL,
        );
    }

    pub fn turn(&mut self, right_degrees: f64, up_degrees: f64) {
        self.target_pitch = None;
        if let Some(helicopter) = &mut self.helicopter {
            helicopter.leave_tour();
        }
        self.heading = (self.heading + right_degrees).rem_euclid(360.0);
        self.pitch = (self.pitch + up_degrees).clamp(-MAX_PITCH_DEG, MAX_PITCH_DEG);
    }

    pub fn update(&mut self, seconds: f64, motion: Motion, surface: f64) {
        let settling = 1.0 - (-SETTLE_RESPONSE * seconds).exp();
        if let Some(target) = self.target_pitch {
            self.pitch += (target - self.pitch) * settling;
        }
        let effort = f64::from(self.is_grounded && !motion.is_still());
        self.sway += (effort - self.sway) * (1.0 - (-SWAY_RESPONSE * seconds).exp());
        if !motion.is_still() {
            if !self.is_grounded {
                self.height_above_surface = None;
            }
            self.walk(seconds, motion, surface);
        }
        if let Some(offset) = self.height_above_surface {
            self.height += (surface + offset - self.height) * settling;
        }
        self.height = self.height.min(MAX_HEIGHT_M);
    }

    pub fn fly_helicopter(
        &mut self,
        seconds: f64,
        motion: Motion,
        surface: impl Fn(f64, f64) -> f64,
    ) {
        let Some(helicopter) = &mut self.helicopter else {
            return;
        };
        if let Some(target) = self.target_pitch {
            self.pitch += (target - self.pitch) * (1.0 - (-SETTLE_RESPONSE * seconds).exp());
        }
        let position = (self.latitude, self.longitude);
        self.heading = helicopter.steer(seconds, motion, position, self.heading);
        (self.latitude, self.longitude) = helicopter.advance(seconds, position, self.heading);
        let ahead = GroundAhead::measure(self.latitude, self.longitude, self.heading, surface);
        self.height = helicopter.next_height(seconds, self.height, &ahead);
    }

    pub fn pose(&self, floor: f64) -> Pose {
        let eye = Geodetic::new(
            self.latitude,
            self.longitude,
            self.height.max(floor + EYE_HEIGHT_M) + self.head_rise(),
        );
        let frame = eye.enu_frame();
        let (sin_heading, cos_heading) = self.heading.to_radians().sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.to_radians().sin_cos();
        let ahead = frame.north * cos_heading + frame.east * sin_heading;
        let forward = ahead * cos_pitch + frame.up * sin_pitch;
        let up = frame.up * cos_pitch - ahead * sin_pitch;
        Pose {
            eye: frame.origin,
            forward,
            right: forward.cross(up),
            up,
            geodetic: eye,
        }
    }

    fn head_rise(&self) -> f64 {
        self.sway * HEAD_RISE_M * (std::f64::consts::TAU * self.steps).sin()
    }

    fn walk(&mut self, seconds: f64, motion: Motion, surface: f64) {
        let (boost, step_length) = match (motion.fast, self.is_grounded) {
            (true, true) => (RUNNING_FACTOR, RUNNING_STEP_M),
            (true, false) => (FAST_FACTOR, RUNNING_STEP_M),
            (false, _) => (1.0, WALKING_STEP_M),
        };
        if self.is_grounded {
            let walked = self.speed(surface) * boost * seconds;
            self.steps = (self.steps + walked / step_length).fract();
        }
        let (sin_heading, cos_heading) = self.heading.to_radians().sin_cos();
        let (sin_pitch, cos_pitch) = if self.is_grounded {
            (0.0, 1.0)
        } else {
            self.pitch.to_radians().sin_cos()
        };
        let direction = DVec3::new(
            motion.forward * cos_pitch * sin_heading + motion.right * cos_heading,
            motion.forward * cos_pitch * cos_heading - motion.right * sin_heading,
            motion.forward * sin_pitch + motion.up,
        )
        .normalize_or_zero();
        let step = direction * self.speed(surface) * boost * seconds;
        let radius = SEMI_MAJOR_AXIS_M + self.height;
        self.latitude = (self.latitude + (step.y / radius).to_degrees()).clamp(-89.9, 89.9);
        let parallel = radius * self.latitude.to_radians().cos();
        self.longitude = wrap_longitude(self.longitude + (step.x / parallel).to_degrees());
        if !self.is_grounded {
            self.height += step.z;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forward() -> Motion {
        Motion {
            forward: 1.0,
            ..Motion::default()
        }
    }

    #[test]
    fn keeps_position_and_direction_from_another_pose() {
        for (heading, pitch) in [(0.0, -89.0), (135.0, -20.0), (300.0, 40.0)] {
            let original = Walker::new(Geodetic::new(-3.8, -32.4, 500.0), heading, pitch);
            let pose = original.pose(0.0);
            let copy = Walker::from_pose(&pose).pose(0.0);
            assert!(copy.eye.distance(pose.eye) < 1e-3);
            assert!(copy.forward.distance(pose.forward) < 1e-6);
        }
    }

    #[test]
    fn walks_north_at_walking_speed_on_the_ground() {
        let mut walker = Walker::new(Geodetic::new(0.0, 0.0, 5_000.0), 0.0, -80.0);
        walker.land();
        walker.update(60.0, Motion::default(), 100.0);
        assert!((walker.height - 101.8).abs() < 1e-6 && walker.pitch.abs() < 1e-6);
        for _ in 0..100 {
            walker.update(0.1, forward(), 100.0);
        }
        let travelled = walker.latitude.to_radians() * SEMI_MAJOR_AXIS_M;
        assert!((travelled - 15.0).abs() < 0.1, "{travelled}");
        assert!((walker.height - 101.8).abs() < 1e-6);
    }

    #[test]
    fn the_head_moves_little_and_only_while_walking() {
        let mut walker = Walker::new(Geodetic::new(0.0, 0.0, 10.0), 0.0, 0.0);
        walker.stand_at(0.0, 0.0, 10.0);
        walker.land();
        let height = |walker: &Walker| walker.pose(10.0).geodetic.height_m - 10.0 - EYE_HEIGHT_M;
        let mut highest: f64 = 0.0;
        for _ in 0..300 {
            walker.update(1.0 / 60.0, forward(), 10.0);
            highest = highest.max(height(&walker).abs());
        }
        assert!(highest > 0.015 && highest <= HEAD_RISE_M, "{highest}");
        walker.update(5.0, Motion::default(), 10.0);
        assert!(height(&walker).abs() < 1e-6);
    }

    #[test]
    fn running_is_three_times_walking() {
        let distance = |fast| {
            let mut walker = Walker::new(Geodetic::new(0.0, 0.0, 0.0), 0.0, 0.0);
            walker.land();
            walker.update(1.0, Motion { fast, ..forward() }, 0.0);
            walker.latitude
        };
        assert!((distance(true) / distance(false) - 3.0).abs() < 1e-3);
    }

    #[test]
    fn never_enters_the_terrain() {
        let mut walker = Walker::new(Geodetic::new(0.0, 0.0, 300.0), 0.0, -89.0);
        for _ in 0..200 {
            walker.update(0.1, forward(), 250.0);
        }
        assert!(walker.pose(250.0).geodetic.height_m >= 250.0 + EYE_HEIGHT_M);
    }

    #[test]
    fn hovering_place_stops_hovering_when_the_user_moves() {
        let mut walker = Walker::new(Geodetic::new(0.0, 0.0, 0.0), 0.0, 0.0);
        walker.height_above_surface = Some(20.0);
        walker.update(60.0, Motion::default(), 0.0);
        assert_eq!(walker.height, 20.0);
        walker.update(0.1, forward(), 0.0);
        assert_eq!(walker.height_above_surface, None);
    }
}
