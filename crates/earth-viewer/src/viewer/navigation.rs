use earth_core::geodesy::Geodetic;
use earth_core::solar::Body;
use winit::event::MouseButton;

use super::{TURN_DEGREES_PER_SECOND, Viewer};
use crate::camera::{Camera, CameraMode, Scene};

const ZOOM_STEP_NOTCHES: f64 = 3.106_283_7;
const LOOK_DEGREES_PER_PIXEL: f64 = 0.1;
const PANNED_HEIGHTS_PER_SECOND: f64 = 0.8;
const PANNED_SCREENS_PER_SECOND: f64 = 0.6;

#[derive(Clone, Copy)]
pub(super) enum Drag {
    Map { pointer: (f64, f64) },
    Around { anchor: Option<Geodetic> },
    Globe,
    Look,
}

impl Viewer {
    fn moves_like_a_map(&self) -> bool {
        self.camera.body() == Body::Earth
            && matches!(self.camera.mode(), CameraMode::Orbit | CameraMode::Free)
    }

    pub(super) fn change_camera<T>(&mut self, change: impl FnOnce(&mut Camera, &Scene) -> T) -> T {
        let mut camera = self.camera.clone();
        let system = self.current_system();
        let floor = |latitude, longitude| self.floor_below(latitude, longitude);
        let surface = |latitude, longitude| self.surface_below(latitude, longitude);
        let scene = Scene {
            system: &system,
            floor: &floor,
            surface: &surface,
            viewport: self.viewport,
        };
        let result = change(&mut camera, &scene);
        self.camera = camera;
        result
    }

    fn point_at(&mut self, pixel: (f64, f64)) -> Option<Geodetic> {
        let pose = self.change_camera(|camera, scene| camera.pose_in(scene));
        let eye = pose.geodetic;
        let sea = self
            .tides()
            .height_m(eye.latitude_deg, eye.longitude_deg, self.clock.now());
        let sea = if self.shows_sea && eye.height_m > sea {
            sea
        } else {
            f64::NEG_INFINITY
        };
        self.pick(&pose, pixel, sea)
    }

    fn centre(&self) -> (f64, f64) {
        (self.viewport.width / 2.0, self.viewport.height / 2.0)
    }

    pub fn start_drag(&mut self, button: MouseButton) -> bool {
        self.camera.stop_motion();
        let is_left = button == MouseButton::Left;
        if !matches!(
            button,
            MouseButton::Left | MouseButton::Right | MouseButton::Middle
        ) {
            return false;
        }
        let drag = if self.moves_like_a_map() {
            if is_left && !self.keys.control {
                let pointer = self.cursor;
                let anchor = self.point_at(pointer);
                self.camera.start_grab(anchor);
                Drag::Map { pointer }
            } else {
                let anchor = self.point_at(self.centre());
                Drag::Around { anchor }
            }
        } else if button == MouseButton::Middle {
            return false;
        } else if is_left {
            Drag::Globe
        } else {
            Drag::Look
        };
        self.drag = Some(drag);
        true
    }

    pub fn drag_by(&mut self, dx: f64, dy: f64) {
        let sign = if self.inverts_mouse { -1.0 } else { 1.0 };
        let (dx, dy) = (dx * sign, dy * sign);
        if self.menu.is_some() {
            return;
        }
        match self.drag {
            Some(Drag::Map { pointer }) => {
                let pointer = (pointer.0 + dx, pointer.1 + dy);
                self.drag = Some(Drag::Map { pointer });
                self.change_camera(|camera, scene| camera.grab_to(pointer, (dx, dy), scene));
            }
            Some(Drag::Around { anchor }) => {
                self.change_camera(|camera, scene| {
                    camera.swing(anchor, dx * 0.3, -dy * 0.3, scene);
                });
            }
            Some(Drag::Globe) => self.camera.drag(dx, dy, self.viewport.height),
            Some(Drag::Look) => self.camera.rotate(dx, dy),
            None => {}
        }
    }

    pub fn end_drag(&mut self, glides: bool) {
        self.drag = None;
        self.camera.end_grab(glides);
    }

    pub fn wheel(&mut self, notches: f64) {
        self.zoom_toward(self.cursor, notches);
    }

    pub fn double_click(&mut self, button: MouseButton) {
        let steps = match button {
            MouseButton::Left => ZOOM_STEP_NOTCHES,
            MouseButton::Right => -ZOOM_STEP_NOTCHES,
            _ => return,
        };
        if self.camera.body() != Body::Earth || self.moves_like_a_map() {
            self.zoom_toward(self.cursor, steps);
        }
    }

    pub fn zoom_at_centre(&mut self, steps: f64) {
        if self.camera.body() != Body::Earth || self.moves_like_a_map() {
            self.zoom_toward(self.centre(), steps * ZOOM_STEP_NOTCHES);
        }
    }

    fn zoom_toward(&mut self, pixel: (f64, f64), notches: f64) {
        if !self.moves_like_a_map() {
            self.camera.zoom(notches);
            return;
        }
        let anchor = self.point_at(pixel);
        self.change_camera(|camera, scene| camera.zoom_at(pixel, anchor, notches, scene));
    }

    pub fn toggle_walking(&mut self) {
        self.enter_mode(if self.camera.mode() == CameraMode::Ground {
            CameraMode::Free
        } else {
            CameraMode::Ground
        });
    }

    pub fn can_look_around(&self) -> bool {
        self.menu.is_none()
            && self.ui.panel.is_none()
            && self.camera.body() == Body::Earth
            && self.camera.mode() != CameraMode::Orbit
    }

    pub fn look_around(&mut self, right_pixels: f64, down_pixels: f64) {
        if self.can_look_around() {
            let up = if self.inverts_mouse { 1.0 } else { -1.0 };
            self.camera.turn(
                right_pixels * LOOK_DEGREES_PER_PIXEL,
                down_pixels * up * LOOK_DEGREES_PER_PIXEL,
            );
        }
    }

    pub(super) fn steer_with_arrows(&mut self, seconds: f64) {
        let (right, up) = self.keys.turning();
        if right == 0.0 && up == 0.0 {
            return;
        }
        let step = TURN_DEGREES_PER_SECOND * seconds;
        if self.moves_like_a_map() {
            if self.keys.fast {
                let anchor = self.point_at(self.centre());
                self.change_camera(|camera, scene| {
                    camera.swing(anchor, right * step, up * step, scene);
                });
            } else {
                let heights = PANNED_HEIGHTS_PER_SECOND * seconds;
                self.change_camera(|camera, scene| {
                    camera.pan(right * heights, up * heights, scene);
                });
            }
        } else if self.camera.body() != Body::Earth && !self.keys.fast {
            let pixels = PANNED_SCREENS_PER_SECOND * seconds * self.viewport.height;
            self.camera
                .drag(-right * pixels, up * pixels, self.viewport.height);
        } else {
            self.camera.turn(right * step, up * step);
        }
    }
}

#[cfg(test)]
mod tests;
