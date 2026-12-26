use earth_core::geodesy::wrap_longitude;
use earth_core::solar::Body;

use super::{Camera, MAX_RANGE_M, MAX_TILT_DEG, MIN_EARTH_RANGE_M, VERTICAL_FOV, ZOOM_PER_NOTCH};

const MIN_BODY_RANGE_IN_RADII: f64 = 0.2;
const DEGREES_PER_PIXEL: f64 = 0.15;

impl Camera {
    pub fn zoom(&mut self, notches: f64) {
        if self.ride_mut().is_some() {
            return;
        }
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
        if let Some(ride) = self.ride_mut() {
            ride.look(
                -right_pixels * DEGREES_PER_PIXEL,
                down_pixels * DEGREES_PER_PIXEL,
            );
            return;
        }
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
        if let Some(ride) = self.ride_mut() {
            ride.look(
                -right_pixels * DEGREES_PER_PIXEL,
                down_pixels * DEGREES_PER_PIXEL,
            );
            return;
        }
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
        if let Some(ride) = self.ride_mut() {
            ride.look(right_degrees, up_degrees);
            return;
        }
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
}
