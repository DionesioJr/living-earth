use earth_core::geodesy::{Geodetic, intersect_ellipsoid};
use earth_core::solar::Body;

use super::{Camera, CameraMode, MAX_TILT_DEG, MIN_EARTH_RANGE_M, Pose, View, map};
use crate::helicopter::{DEFAULT_HEIGHT_M, DEFAULT_SPEED_KM_H, Helicopter, STARTING_PITCH_DEG};
use crate::places::{EyeHeight, Place};
use crate::walker::Walker;

impl Camera {
    pub fn enter_mode(&mut self, mode: CameraMode, pose: &Pose, ground: f64) {
        match mode {
            CameraMode::Orbit => self.enter_orbit(pose, ground),
            CameraMode::Free => self.enter_free(pose),
            CameraMode::Ground => {
                let above = pose.geodetic;
                let (latitude, longitude) = match self.walker {
                    Some(_) => (above.latitude_deg, above.longitude_deg),
                    None => self.focus(),
                };
                self.enter_free(pose);
                self.forget_position();
                if let Some(walker) = &mut self.walker {
                    walker.stand_at(latitude, longitude, ground);
                }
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
        self.forget_position();
        self.walker = Some(Walker::new(eye, heading, pitch));
    }

    pub fn walker_view(&self) -> Option<(Geodetic, f64, f64)> {
        self.walker.map(|walker| {
            let eye = Geodetic::new(walker.latitude, walker.longitude, walker.height);
            (eye, walker.heading, walker.pitch)
        })
    }

    pub fn raise_eyes(&mut self, pitch: f64) {
        if let Some(walker) = &mut self.walker {
            walker.pitch = pitch;
            walker.target_pitch = Some(pitch);
        }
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
        self.forget_position();
        self.follow(walker);
    }
}
