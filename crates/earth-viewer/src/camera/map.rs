mod anchor;
mod placement;

use earth_core::geodesy::Geodetic;
use earth_core::solar::{Body, SolarSystem};

#[cfg(test)]
use super::MIN_EARTH_RANGE_M;
use super::{Camera, MIN_CLEARANCE_M, Pose, VERTICAL_FOV, ZOOM_PER_NOTCH, ZOOM_RESPONSE};
use placement::Placement;

const MAX_GRAB_STRETCH: f64 = 150.0;
const ZOOM_SETTLED: f64 = 1.0e-4;
const MIN_PAN_HEIGHT_M: f64 = 20.0;
const VELOCITY_RESPONSE: f64 = 25.0;
const GLIDE_DAMPING: f64 = 7.0;
const GLIDE_SECONDS: f64 = 0.5;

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

impl State {
    pub(super) fn is_grabbing(&self) -> bool {
        self.grab.is_some()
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
}

#[cfg(test)]
mod tests;
