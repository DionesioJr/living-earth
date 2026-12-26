use std::thread;
use std::time::{Duration, Instant};

use winit::keyboard::{Key, NamedKey};

use super::{App, IDLE_FRAME_INTERVAL, RATE_WINDOW_SECONDS};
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

impl App {
    pub(super) fn measure_rate(&mut self, frame_seconds: f64) {
        if frame_seconds >= IDLE_FRAME_INTERVAL.as_secs_f64() && self.viewer.is_idle() {
            self.rate_started = Instant::now();
            self.rate_frames = 0;
            return;
        }
        self.rate_frames += 1;
        let elapsed = self.rate_started.elapsed().as_secs_f64();
        if elapsed >= RATE_WINDOW_SECONDS {
            self.viewer
                .observe_rate(f64::from(self.rate_frames) / elapsed);
            self.rate_started = Instant::now();
            self.rate_frames = 0;
        }
    }
}
