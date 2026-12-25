use earth_core::solar::Body;

use super::Viewer;
use crate::camera::{CameraMode, Sight};
use crate::format;
use crate::menu::{Menu, MenuKind};

impl Viewer {
    pub fn open_search(&mut self, text: &str) {
        let mut menu = Menu::open(MenuKind::Places);
        menu.text = text.to_owned();
        self.menu = Some(menu);
        self.refresh_search();
    }

    pub fn refresh_search(&mut self) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        if menu.kind != MenuKind::Places {
            return;
        }
        let is_destination = format::parse_destination(&menu.text).is_ok();
        menu.hits = if is_destination {
            Vec::new()
        } else {
            self.search.find(&menu.text)
        };
        menu.note = if is_destination {
            Some("Enter: ir para as coordenadas")
        } else if menu.text.trim().is_empty() {
            None
        } else {
            self.search.unavailable()
        };
        menu.selected = 0;
    }

    pub(super) fn receive_search(&mut self) {
        if self.search.receive() {
            self.refresh_search();
        }
    }

    pub fn arrive(&mut self, sight: Sight) {
        let mode = self.camera.mode();
        let speed = self.camera.helicopter().map(|flying| flying.speed_m_s);
        let system = self.current_system();
        if mode != CameraMode::Orbit && self.camera.body() == Body::Earth {
            self.enter_mode(CameraMode::Orbit);
        }
        self.camera.fly_to_sight(sight, mode, speed, &system);
    }
}
