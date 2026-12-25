use earth_core::geodesy::{Geodetic, intersect_ellipsoid, wrap_longitude};
use earth_core::solar::{Body, SolarSystem};
use glam::{DQuat, DVec3};

use super::{
    Camera, MAX_RANGE_M, MAX_TILT_DEG, MIN_CLEARANCE_M, MIN_EARTH_RANGE_M, Pose, VERTICAL_FOV,
    View, ZOOM_PER_NOTCH, ZOOM_RESPONSE,
};
use crate::walker::Walker;

const POLAR_LATITUDE_DEG: f64 = 80.0;
const MIN_FLYING_TILT_DEG: f64 = 1.5;
const MAX_GRAB_STRETCH: f64 = 150.0;
const SOLVE_STEPS: usize = 16;
const SOLVED_M: f64 = 1.0e-4;
const MIN_ZOOM_DISTANCE_M: f64 = 5.0;
const ZOOM_SETTLED: f64 = 1.0e-4;
const MIN_PAN_HEIGHT_M: f64 = 20.0;
const VELOCITY_RESPONSE: f64 = 25.0;
const GLIDE_DAMPING: f64 = 7.0;
const GLIDE_SECONDS: f64 = 0.5;
const MAX_FLYING_HEIGHT_M: f64 = 5.0e7;

#[derive(Clone, Copy, Default, Debug)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
}

pub struct Scene<'a> {
    pub system: &'a SolarSystem,
    pub floor: &'a dyn Fn(f64, f64) -> f64,
    pub surface: &'a dyn Fn(f64, f64) -> f64,
    pub viewport: Viewport,
}

#[derive(Clone, Default)]
pub(super) struct State {
    pub(super) pins_ground: bool,
    grab: Option<Grab>,
    zoom: Option<Zoom>,
    glide: Option<Glide>,
}

#[derive(Clone, Copy)]
struct Grab {
    anchor: Option<Geodetic>,
    previous: Option<(f64, f64)>,
    velocity: (f64, f64),
}

#[derive(Clone, Copy)]
struct Zoom {
    pixel: (f64, f64),
    anchor: Option<Geodetic>,
    remaining: f64,
}

#[derive(Clone, Copy)]
struct Glide {
    velocity: (f64, f64),
    age: f64,
}

#[derive(Clone, Copy)]
struct Placement {
    latitude: f64,
    longitude: f64,
    heading: f64,
}

impl State {
    pub(super) fn is_grabbing(&self) -> bool {
        self.grab.is_some()
    }
}

impl Pose {
    pub fn ray(&self, pixel: (f64, f64), viewport: Viewport) -> DVec3 {
        let slope = (VERTICAL_FOV / 2.0).tan();
        let x = (pixel.0 / viewport.width * 2.0 - 1.0) * slope * viewport.width / viewport.height;
        let y = (1.0 - pixel.1 / viewport.height * 2.0) * slope;
        (self.forward + self.right * x + self.up * y).normalize()
    }
}

impl Placement {
    fn up(self) -> DVec3 {
        Geodetic::new(self.latitude, self.longitude, 0.0).up()
    }

    fn ahead(self) -> DVec3 {
        let frame = Geodetic::new(self.latitude, self.longitude, 0.0).enu_frame();
        let (sin, cos) = self.heading.to_radians().sin_cos();
        frame.north * cos + frame.east * sin
    }

    fn is_polar(self) -> bool {
        self.latitude.abs() > POLAR_LATITUDE_DEG
    }

    fn rotated(self, turn: DQuat, keeps_heading: bool) -> Self {
        let to = Geodetic::from_direction(turn * self.up());
        let heading = if keeps_heading {
            self.heading
        } else {
            let frame = to.enu_frame();
            let ahead = turn * self.ahead();
            ahead
                .dot(frame.east)
                .atan2(ahead.dot(frame.north))
                .to_degrees()
                .rem_euclid(360.0)
        };
        Self {
            latitude: to.latitude_deg,
            longitude: to.longitude_deg,
            heading,
        }
    }

    fn travelled(self, right_m: f64, forward_m: f64) -> Self {
        let up = self.up();
        let ahead = self.ahead();
        let direction = ahead * forward_m + ahead.cross(up) * right_m;
        let angle = direction.length() / Body::Earth.mean_radius_m();
        let Some(axis) = up.cross(direction).try_normalize() else {
            return self;
        };
        self.rotated(DQuat::from_axis_angle(axis, angle), !self.is_polar())
    }

    fn brought(self, from: Geodetic, to: Geodetic) -> Self {
        let is_polar = self.is_polar()
            || from.latitude_deg.abs() > POLAR_LATITUDE_DEG
            || to.latitude_deg.abs() > POLAR_LATITUDE_DEG;
        if !is_polar {
            return Self {
                latitude: self.latitude + to.latitude_deg - from.latitude_deg,
                longitude: wrap_longitude(self.longitude + to.longitude_deg - from.longitude_deg),
                ..self
            };
        }
        let (from, to) = (from.up(), to.up());
        let cross = from.cross(to);
        match cross.try_normalize() {
            Some(axis) => {
                let angle = cross.length().atan2(from.dot(to));
                self.rotated(DQuat::from_axis_angle(axis, angle), false)
            }
            None => self,
        }
    }

    fn distance_to(self, other: Self) -> f64 {
        self.up().angle_between(other.up()) * Body::Earth.mean_radius_m()
    }

    fn toward(self, other: Self, fraction: f64) -> Self {
        Self {
            latitude: self.latitude + (other.latitude - self.latitude) * fraction,
            longitude: wrap_longitude(
                self.longitude + wrap_longitude(other.longitude - self.longitude) * fraction,
            ),
            heading: (self.heading + wrap_longitude(other.heading - self.heading) * fraction)
                .rem_euclid(360.0),
        }
    }
}

impl Camera {
    pub fn pose_in(&self, scene: &Scene) -> Pose {
        self.pose(scene.system, scene.floor)
    }

    pub fn is_animating(&self) -> bool {
        self.map.zoom.is_some() || self.map.glide.is_some()
    }

    pub fn stop_motion(&mut self) {
        self.map.zoom = None;
        self.map.glide = None;
    }

    pub fn start_grab(&mut self, anchor: Option<Geodetic>) {
        self.map.grab = Some(Grab {
            anchor,
            previous: None,
            velocity: (0.0, 0.0),
        });
    }

    pub fn grab_to(&mut self, pixel: (f64, f64), moved: (f64, f64), scene: &Scene) {
        let Some(grab) = self.map.grab else {
            return;
        };
        if !self.take_control() {
            return;
        }
        if grab.previous.is_none() {
            let here = self.placement();
            if let Some(grab) = &mut self.map.grab {
                grab.previous = Some((here.latitude, here.longitude));
            }
        }
        let eye = self.pose_in(scene).geodetic;
        let pixel_size = |height: f64| {
            2.0 * (VERTICAL_FOV / 2.0).tan() * height.abs().max(MIN_CLEARANCE_M)
                / scene.viewport.height
        };
        match grab.anchor {
            Some(anchor) => {
                let metres = pixel_size(eye.height_m - anchor.height_m);
                let limit = MAX_GRAB_STRETCH * metres * moved.0.hypot(moved.1);
                self.bring_under(pixel, anchor, limit, scene);
            }
            None => {
                let metres =
                    pixel_size(eye.height_m - (scene.surface)(eye.latitude_deg, eye.longitude_deg));
                let to = self
                    .placement()
                    .travelled(-moved.0 * metres, moved.1 * metres);
                self.place(to);
            }
        }
    }

    pub fn end_grab(&mut self, glides: bool) {
        if let Some(grab) = self.map.grab.take()
            && glides
            && grab.velocity != (0.0, 0.0)
        {
            self.map.glide = Some(Glide {
                velocity: grab.velocity,
                age: 0.0,
            });
        }
    }

    pub fn pan(&mut self, right_heights: f64, forward_heights: f64, scene: &Scene) {
        if !self.take_control() {
            return;
        }
        let eye = self.pose_in(scene).geodetic;
        let height = (eye.height_m - (scene.surface)(eye.latitude_deg, eye.longitude_deg))
            .max(MIN_PAN_HEIGHT_M)
            .min(Body::Earth.mean_radius_m());
        let to = self
            .placement()
            .travelled(right_heights * height, forward_heights * height);
        self.place(to);
    }

    pub fn swing(
        &mut self,
        anchor: Option<Geodetic>,
        right_degrees: f64,
        up_degrees: f64,
        scene: &Scene,
    ) {
        if !self.take_control() {
            return;
        }
        let Some(anchor) = anchor else {
            self.turn(right_degrees, up_degrees);
            return;
        };
        self.orbit_point(anchor, right_degrees, up_degrees, scene);
    }

    pub fn zoom_at(
        &mut self,
        pixel: (f64, f64),
        anchor: Option<Geodetic>,
        notches: f64,
        scene: &Scene,
    ) {
        let pending = self.map.zoom.map_or(0.0, |zoom| zoom.remaining);
        if !self.take_control() {
            return;
        }
        self.map.glide = None;
        if self.walker.is_none() {
            let Some(anchor) = anchor else {
                self.map.zoom = None;
                self.zoom(notches);
                return;
            };
            let centre = (scene.viewport.width / 2.0, scene.viewport.height / 2.0);
            if let Some(focus) = self.point_under(centre, anchor.height_m, scene) {
                self.orbit_point(focus, 0.0, 0.0, scene);
            }
        }
        self.map.zoom = Some(Zoom {
            pixel,
            anchor,
            remaining: pending - notches * ZOOM_PER_NOTCH.ln(),
        });
    }

    pub fn animate(&mut self, seconds: f64, scene: &Scene) {
        if let Some(mut zoom) = self.map.zoom.take() {
            let mut part = zoom.remaining * (1.0 - (-ZOOM_RESPONSE * seconds).exp());
            if (zoom.remaining - part).abs() < ZOOM_SETTLED {
                part = zoom.remaining;
            }
            zoom.remaining -= part;
            self.zoom_by(part.exp(), zoom, scene);
            if zoom.remaining != 0.0 {
                self.map.zoom = Some(zoom);
            }
        }
        if let Some(mut glide) = self.map.glide.take() {
            let (right, forward) = glide.velocity;
            let to = self
                .placement()
                .travelled(right * seconds, forward * seconds);
            self.place(to);
            let damping = (-GLIDE_DAMPING * seconds).exp();
            glide.velocity = (right * damping, forward * damping);
            glide.age += seconds;
            if glide.age < GLIDE_SECONDS {
                self.map.glide = Some(glide);
            }
        }
        if seconds > 0.0 {
            self.measure_grab(seconds);
        }
    }

    fn measure_grab(&mut self, seconds: f64) {
        let here = self.placement();
        let Some(grab) = &mut self.map.grab else {
            return;
        };
        let Some((latitude, longitude)) = grab.previous.replace((here.latitude, here.longitude))
        else {
            return;
        };
        let frame = Geodetic::new(latitude, longitude, 0.0).enu_frame();
        let step = (here.up() - frame.up) * Body::Earth.mean_radius_m() / seconds;
        let (east, north) = (step.dot(frame.east), step.dot(frame.north));
        let (sin, cos) = here.heading.to_radians().sin_cos();
        let right = east * cos - north * sin;
        let forward = north * cos + east * sin;
        let blend = 1.0 - (-VELOCITY_RESPONSE * seconds).exp();
        grab.velocity.0 += (right - grab.velocity.0) * blend;
        grab.velocity.1 += (forward - grab.velocity.1) * blend;
    }

    fn take_control(&mut self) -> bool {
        if self.view.body != Body::Earth || self.is_travelling() {
            return false;
        }
        match &mut self.walker {
            Some(walker) => {
                walker.height_above_surface = None;
                walker.target_pitch = None;
            }
            None => {
                self.release();
                self.map.pins_ground = true;
            }
        }
        true
    }

    fn placement(&self) -> Placement {
        match &self.walker {
            Some(walker) => Placement {
                latitude: walker.latitude,
                longitude: walker.longitude,
                heading: walker.heading,
            },
            None => Placement {
                latitude: self.view.latitude,
                longitude: self.view.longitude,
                heading: self.view.heading,
            },
        }
    }

    fn place(&mut self, to: Placement) {
        let latitude = to.latitude.clamp(-90.0, 90.0);
        match &mut self.walker {
            Some(walker) => {
                walker.latitude = latitude;
                walker.longitude = to.longitude;
                walker.heading = to.heading;
            }
            None => {
                self.view.latitude = latitude;
                self.view.longitude = to.longitude;
                self.view.heading = to.heading;
            }
        }
        self.earth_focus = self.focus();
    }

    fn point_under(&self, pixel: (f64, f64), height: f64, scene: &Scene) -> Option<Geodetic> {
        let pose = self.pose_in(scene);
        let direction = pose.ray(pixel, scene.viewport);
        let (near, far) = intersect_ellipsoid(pose.eye, direction, height)?;
        let distance = if near > 0.0 { near } else { far };
        Some(Geodetic::from_ecef(pose.eye + direction * distance))
    }

    fn bring_under(&mut self, pixel: (f64, f64), anchor: Geodetic, limit: f64, scene: &Scene) {
        let start = self.placement();
        let Some(under) = self.point_under(pixel, anchor.height_m, scene) else {
            return;
        };
        let first = start.brought(under, anchor);
        let wanted = start.distance_to(first);
        if wanted > limit {
            self.place(start.toward(first, limit / wanted));
            return;
        }
        let target = anchor.to_ecef();
        let mut best = (under.to_ecef().distance(target), start);
        self.place(first);
        for _ in 0..SOLVE_STEPS {
            let Some(under) = self.point_under(pixel, anchor.height_m, scene) else {
                break;
            };
            let error = under.to_ecef().distance(target);
            if error < best.0 {
                best = (error, self.placement());
            }
            if error < SOLVED_M {
                break;
            }
            let next = self.placement().brought(under, anchor);
            self.place(next);
        }
        self.place(best.1);
    }

    fn set_eye_height(&mut self, height: f64) {
        match &mut self.walker {
            Some(walker) => walker.height = height.min(MAX_FLYING_HEIGHT_M),
            None => {
                self.view.range = self
                    .range_for_altitude(self.view, height)
                    .clamp(MIN_EARTH_RANGE_M, MAX_RANGE_M);
                self.target_range = self.view.range;
            }
        }
    }

    fn zoom_by(&mut self, scale: f64, zoom: Zoom, scene: &Scene) {
        let pose = self.pose_in(scene);
        let eye = pose.geodetic;
        let surface = (scene.surface)(eye.latitude_deg, eye.longitude_deg);
        let was_above = eye.height_m >= surface + MIN_CLEARANCE_M - 1.0e-3;
        let height = match zoom.anchor {
            Some(anchor) => {
                let target = anchor.to_ecef();
                let distance = pose.eye.distance(target);
                let scale = scale.max((MIN_ZOOM_DISTANCE_M / distance).min(1.0));
                Geodetic::from_ecef(target + (pose.eye - target) * scale).height_m
            }
            None => surface + (eye.height_m - surface) * scale,
        };
        self.set_eye_height(height);
        if let Some(anchor) = zoom.anchor {
            self.bring_under(zoom.pixel, anchor, f64::INFINITY, scene);
        }
        let eye = self.pose_in(scene).geodetic;
        let lowest = (scene.surface)(eye.latitude_deg, eye.longitude_deg) + MIN_CLEARANCE_M;
        if was_above && eye.height_m < lowest {
            self.set_eye_height(lowest);
            if let Some(anchor) = zoom.anchor {
                self.bring_under(zoom.pixel, anchor, f64::INFINITY, scene);
            }
        }
    }

    fn orbit_point(&mut self, point: Geodetic, right_degrees: f64, up_degrees: f64, scene: &Scene) {
        let pose = self.pose_in(scene);
        let frame = point.enu_frame();
        let offset = pose.eye - frame.origin;
        let range = offset.length();
        let back = offset / range;
        let tilt = back.dot(frame.up).clamp(-1.0, 1.0).acos().to_degrees();
        let ahead = if tilt < 1.0 { pose.up } else { -back };
        let heading = ahead
            .dot(frame.east)
            .atan2(ahead.dot(frame.north))
            .to_degrees();
        let lowest = if self.walker.is_some() {
            MIN_FLYING_TILT_DEG
        } else {
            0.0
        };
        let wanted = if up_degrees == 0.0 {
            tilt
        } else {
            (tilt + up_degrees).clamp(lowest, MAX_TILT_DEG.max(tilt))
        };
        let view = View {
            body: Body::Earth,
            latitude: point.latitude_deg,
            longitude: point.longitude_deg,
            heading: (heading + right_degrees).rem_euclid(360.0),
            tilt: wanted,
            range,
        };
        match &mut self.walker {
            Some(walker) => {
                let turned = Walker::from_pose(&view.pose_from(frame.origin));
                walker.latitude = turned.latitude;
                walker.longitude = turned.longitude;
                walker.height = turned.height;
                walker.heading = turned.heading;
                walker.pitch = turned.pitch;
            }
            None if view.tilt <= MAX_TILT_DEG => {
                self.view = view;
                self.ground = Some(point.height_m);
                self.target_range = range;
            }
            None => {}
        }
        self.earth_focus = self.focus();
    }
}

#[cfg(test)]
mod tests;
