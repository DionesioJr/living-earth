use winit::dpi::PhysicalPosition;
use winit::event::KeyEvent;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::CursorGrabMode;

use super::App;

const HOW_TO_RELEASE: &str = "Mexa o mouse para olhar. Esc solta o mouse";

fn starts_looking(event: &KeyEvent) -> bool {
    matches!(
        event.physical_key,
        PhysicalKey::Code(
            KeyCode::KeyW | KeyCode::KeyA | KeyCode::KeyS | KeyCode::KeyD | KeyCode::Enter
        )
    )
}

impl App {
    pub(super) fn take_mouse(&mut self) {
        let Some(display) = &self.display else {
            return;
        };
        if self.is_looking || !self.viewer.can_look_around() {
            return;
        }
        let window = &display.window;
        let is_held = window
            .set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
            .is_ok();
        if is_held {
            window.set_cursor_visible(false);
            self.is_looking = true;
            self.dragging = None;
            self.viewer.end_drag(false);
            self.viewer.notice = Some(HOW_TO_RELEASE.to_owned());
        }
    }

    pub(super) fn give_mouse_back(&mut self) {
        if !std::mem::take(&mut self.is_looking) {
            return;
        }
        self.viewer.notice = None;
        if let Some(display) = &self.display {
            let (width, height) = display.renderer.size();
            let window = &display.window;
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            let _ = window.set_cursor_position(PhysicalPosition::new(width / 2.0, height / 2.0));
            window.set_cursor_visible(true);
            self.viewer.cursor = (width / 2.0, height / 2.0);
        }
    }

    pub(super) fn follow_keys(&mut self, event: &KeyEvent) {
        if self.is_looking && !self.viewer.can_look_around() {
            self.give_mouse_back();
        } else if event.state.is_pressed() && !event.repeat && starts_looking(event) {
            self.take_mouse();
        }
    }

    pub(super) fn look_by(&mut self, (right, down): (f64, f64)) {
        if !self.is_looking {
            return;
        }
        self.viewer.look_around(right, down);
        if let Some(display) = &self.display {
            display.window.request_redraw();
        }
    }

    pub(super) fn track_movement(&mut self, event: &KeyEvent) {
        let is_down = event.state.is_pressed()
            && self.viewer.menu.is_none()
            && self.viewer.ui.panel.is_none();
        let keys = &mut self.viewer.keys;
        match event.physical_key {
            PhysicalKey::Code(KeyCode::KeyW) => keys.forward = is_down,
            PhysicalKey::Code(KeyCode::Space) => keys.hand_brake = is_down,
            PhysicalKey::Code(KeyCode::KeyS) => keys.back = is_down,
            PhysicalKey::Code(KeyCode::KeyA) => keys.left = is_down,
            PhysicalKey::Code(KeyCode::KeyD) => keys.right = is_down,
            PhysicalKey::Code(KeyCode::KeyR | KeyCode::PageUp) => keys.up = is_down,
            PhysicalKey::Code(KeyCode::KeyF | KeyCode::PageDown) => {
                keys.down = is_down && !keys.control
            }
            PhysicalKey::Code(KeyCode::ArrowLeft) => keys.turn_left = is_down,
            PhysicalKey::Code(KeyCode::ArrowRight) => keys.turn_right = is_down,
            PhysicalKey::Code(KeyCode::ArrowUp) => keys.turn_up = is_down,
            PhysicalKey::Code(KeyCode::ArrowDown) => keys.turn_down = is_down,
            PhysicalKey::Code(KeyCode::ShiftLeft | KeyCode::ShiftRight) => keys.fast = is_down,
            PhysicalKey::Code(KeyCode::ControlLeft | KeyCode::ControlRight) => {
                keys.control = is_down;
            }
            _ => {}
        }
    }
}
