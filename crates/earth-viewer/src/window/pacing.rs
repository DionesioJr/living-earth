use std::thread;
use std::time::{Duration, Instant};

use winit::keyboard::{Key, NamedKey};

use crate::settings_panel::Key as PanelKey;

pub(super) fn panel_key(key: &Key) -> Option<PanelKey> {
    match key {
        Key::Named(NamedKey::ArrowUp) => Some(PanelKey::Up),
        Key::Named(NamedKey::ArrowDown) => Some(PanelKey::Down),
        Key::Named(NamedKey::ArrowLeft) => Some(PanelKey::Left),
        Key::Named(NamedKey::ArrowRight) => Some(PanelKey::Right),
        Key::Named(NamedKey::Enter) => Some(PanelKey::Confirm),
        Key::Named(NamedKey::Escape) => Some(PanelKey::Close),
        _ => None,
    }
}

pub(super) fn present_mode(vsync: bool) -> wgpu::PresentMode {
    if vsync {
        wgpu::PresentMode::AutoVsync
    } else {
        wgpu::PresentMode::AutoNoVsync
    }
}

pub(super) fn pace(last_frame: Instant, rate_limit: u32) {
    if rate_limit > 0 {
        let interval = Duration::from_secs_f64(1.0 / f64::from(rate_limit));
        thread::sleep(interval.saturating_sub(last_frame.elapsed()));
    }
}
