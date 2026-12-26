mod backdrop;
mod display;
mod loading;
mod look;
mod pacing;

use std::time::{Duration, Instant};

use earth_core::solar::Body;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, StartCause,
    WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::WindowId;
#[cfg(windows)]
use winit::{
    platform::windows::{IconExtWindows, WindowAttributesExtWindows},
    window::{Icon, WindowAttributes},
};

use crate::body_style;
use crate::camera::CameraMode;
use crate::menu::{Action, MenuKind};
use crate::startup::later;
use crate::viewer::{Keys, Viewer};
use display::Display;
use loading::{Build, Host, Stage};
use pacing::{pace, panel_key};

const IDLE_FRAME_INTERVAL: Duration = Duration::from_millis(250);
const RATE_WINDOW_SECONDS: f64 = 0.5;
const HOUR_SECONDS: f64 = 3_600.0;
const CLICK_TOLERANCE_PIXELS: f64 = 5.0;
const PIXELS_PER_NOTCH: f64 = 60.0;
const DOUBLE_CLICK_TIME: Duration = Duration::from_millis(400);
const GLIDE_AFTER_PAUSE_UNDER: Duration = Duration::from_millis(80);

fn time_step(by_day: bool) -> f64 {
    if by_day {
        24.0 * HOUR_SECONDS
    } else {
        HOUR_SECONDS
    }
}

struct App {
    viewer: Viewer,
    display: Option<Display>,
    dragging: Option<MouseButton>,
    is_looking: bool,
    drag_distance: f64,
    moved_at: Instant,
    clicked: Option<(Instant, MouseButton, (f64, f64))>,
    last_frame: Instant,
    rate_started: Instant,
    rate_frames: u32,
    scrolled: f64,
    failure: Option<String>,
}

pub fn run(build: impl FnOnce() -> Result<Viewer, String> + Send + 'static) -> Result<(), String> {
    let event_loop =
        EventLoop::new().map_err(|e| format!("Não foi possível abrir a janela: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let build: Build = Box::new(build);
    let mut host = Host {
        stage: Stage::Waiting(Some(build)),
        failure: None,
    };
    event_loop
        .run_app(&mut host)
        .map_err(|e| format!("A janela foi encerrada com erro: {e}"))?;
    let outcome = host.failure.take().map_or(Ok(()), Err);
    if later::is_busy() {
        if let Err(failure) = &outcome {
            eprintln!("Erro: {failure}");
        }
        std::process::exit(i32::from(outcome.is_err()));
    }
    outcome
}

impl App {
    fn new(mut viewer: Viewer, display: Display) -> Self {
        viewer.ui.dpi_scale = display.canvas.window.scale_factor();
        let size = display.canvas.window.inner_size();
        let mut display = display;
        if (size.width, size.height) != (display.canvas.config.width, display.canvas.config.height)
            || display.renderer.size() != (f64::from(size.width), f64::from(size.height))
        {
            display.resize(size.width, size.height);
        }
        let (width, height) = display.renderer.size();
        viewer.cursor = (width / 2.0, height / 2.0);
        display.canvas.window.request_redraw();
        Self {
            viewer,
            display: Some(display),
            dragging: None,
            is_looking: false,
            drag_distance: 0.0,
            moved_at: Instant::now(),
            clicked: None,
            last_frame: Instant::now(),
            rate_started: Instant::now(),
            rate_frames: 0,
            scrolled: 0.0,
            failure: None,
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, failure: String) {
        self.failure = Some(failure);
        event_loop.exit();
    }

    fn move_cursor(&mut self, position: PhysicalPosition<f64>) {
        if self.is_looking {
            return;
        }
        let (previous_x, previous_y) = self.viewer.cursor;
        let (dx, dy) = (position.x - previous_x, position.y - previous_y);
        self.viewer.cursor = (position.x, position.y);
        self.drag_distance += dx.hypot(dy);
        if self.dragging.is_some() {
            self.moved_at = Instant::now();
            self.viewer.drag_by(dx, dy);
        } else {
            self.viewer.hover_settings();
        }
    }

    fn press_button(&mut self, button: MouseButton) {
        if self.is_looking {
            return;
        }
        if self.viewer.ui.panel.is_some() || self.viewer.start_drag(button) {
            self.dragging = Some(button);
            self.drag_distance = 0.0;
        }
    }

    fn release_button(&mut self, button: MouseButton) {
        self.dragging = None;
        let is_click = self.drag_distance < CLICK_TOLERANCE_PIXELS;
        let glides = !is_click && self.moved_at.elapsed() < GLIDE_AFTER_PAUSE_UNDER;
        self.viewer.end_drag(glides);
        if !is_click {
            self.clicked = None;
            return;
        }
        if self.viewer.menu.is_some() {
            self.clicked = None;
            if button == MouseButton::Left {
                self.viewer.click_menu();
            }
            return;
        }
        if self.viewer.ui.panel.is_some() {
            self.clicked = None;
            if button == MouseButton::Left {
                self.viewer.click_settings();
            }
            return;
        }
        if button == MouseButton::Left && self.viewer.click_button() {
            self.clicked = None;
            if self.viewer.camera.mode() == CameraMode::Ground {
                self.take_mouse();
            }
            return;
        }
        let (x, y) = self.viewer.cursor;
        let is_second = self.clicked.take().is_some_and(|(at, previous, (px, py))| {
            previous == button
                && at.elapsed() < DOUBLE_CLICK_TIME
                && (x - px).hypot(y - py) < CLICK_TOLERANCE_PIXELS
        });
        if is_second {
            self.viewer.double_click(button);
            return;
        }
        self.clicked = Some((Instant::now(), button, (x, y)));
        if button == MouseButton::Left {
            self.click();
            self.take_mouse();
        }
    }

    fn turn_wheel(&mut self, notches: f64) {
        if self.viewer.menu.is_none() && self.viewer.ui.panel.is_none() {
            self.viewer.wheel(notches);
            return;
        }
        self.scrolled += notches;
        let steps = self.scrolled.trunc();
        self.scrolled -= steps;
        if self.viewer.ui.panel.is_some() {
            self.viewer.scroll_settings(steps);
        } else {
            self.viewer.move_menu_selection(-steps as isize);
        }
    }

    fn click(&mut self) {
        if let Some(body) = self.viewer.body_under_cursor()
            && body != self.viewer.camera.body()
        {
            self.viewer.travel_to(body);
        }
    }

    fn press_menu_key(&mut self, event: &KeyEvent) {
        match event.logical_key {
            Key::Named(NamedKey::Escape | NamedKey::Tab) => {
                self.viewer.menu = None;
                self.viewer.notice = None;
            }
            Key::Named(NamedKey::ArrowDown) => self.viewer.move_menu_selection(1),
            Key::Named(NamedKey::ArrowUp) => self.viewer.move_menu_selection(-1),
            Key::Named(NamedKey::Enter) => self.viewer.confirm_menu(),
            _ => {
                let Some(menu) = &mut self.viewer.menu else {
                    return;
                };
                if menu.kind != MenuKind::Places {
                    return;
                }
                let previous = menu.text.clone();
                if event.logical_key == Key::Named(NamedKey::Backspace) {
                    menu.text.pop();
                } else {
                    let typed = event.text.as_deref().unwrap_or_default();
                    menu.text.extend(typed.chars().filter(|c| !c.is_control()));
                }
                if menu.text != previous {
                    self.viewer.refresh_search();
                    self.viewer.notice = None;
                }
            }
        }
    }

    fn press_key(&mut self, event: &KeyEvent) {
        if self.viewer.menu.is_some() {
            self.press_menu_key(event);
            return;
        }
        if self.viewer.ui.panel.is_some()
            && let Some(key) = panel_key(&event.logical_key)
        {
            self.viewer.press_settings_key(key);
            return;
        }
        self.viewer.notice = None;
        let keeps_motion = matches!(
            event.physical_key,
            PhysicalKey::Code(KeyCode::ControlLeft | KeyCode::ControlRight)
        ) || matches!(
            event.logical_key.as_ref(),
            Key::Character("+" | "=" | "-" | "_")
        );
        if !keeps_motion {
            self.viewer.camera.stop_motion();
        }
        let viewer = &mut self.viewer;
        match event.logical_key.as_ref() {
            Key::Named(NamedKey::Escape) => self.give_mouse_back(),
            Key::Named(NamedKey::Enter) => viewer.toggle_walking(),
            Key::Named(NamedKey::Tab) => viewer.open_main_menu(),
            Key::Named(NamedKey::F9) => viewer.toggle_settings(),
            Key::Named(NamedKey::Space) => viewer.camera.toggle_helicopter_motion(),
            Key::Named(NamedKey::Backspace) => viewer.perform(Action::Reset),
            Key::Named(NamedKey::F1) => viewer.perform(Action::ToggleCredits),
            Key::Named(NamedKey::F2) => viewer.perform(Action::ToggleUpscaling),
            Key::Named(NamedKey::F3) => viewer.perform(Action::ToggleOcclusion),
            Key::Named(NamedKey::F4) => viewer.perform(Action::ToggleFacades),
            Key::Named(NamedKey::F5) => viewer.perform(Action::TogglePhysicalSky),
            Key::Named(NamedKey::F6) => viewer.perform(Action::ToggleWaves),
            Key::Named(NamedKey::F7) => viewer.perform(Action::ToggleSound),
            Key::Named(NamedKey::F8) => viewer.perform(Action::CycleVolume),
            Key::Character(key) => match key.to_lowercase().as_str() {
                "b" => viewer.perform(Action::ToggleBuildings),
                "c" => viewer.cycle_mode(),
                "e" => viewer.perform(Action::CycleExaggeration),
                "g" | "/" => viewer.perform(Action::OpenPlaces),
                "f" if viewer.keys.control => viewer.perform(Action::OpenPlaces),
                "j" => viewer.clock.step(-time_step(viewer.keys.fast)),
                "k" => viewer.clock.step(time_step(viewer.keys.fast)),
                "i" => viewer.perform(Action::ToggleNames),
                "z" => viewer.perform(Action::ToggleClouds),
                "h" => viewer.perform(Action::ToggleSnow),
                "l" => viewer.perform(Action::ToggleRealSun),
                "m" => viewer.perform(Action::ToggleSea),
                "n" => viewer.perform(Action::ReturnToNow),
                "o" => viewer.perform(Action::ToggleOrbits),
                "p" => viewer.clock.toggle_pause(),
                "q" => viewer.perform(Action::CycleQuality),
                "t" => viewer.travel_to(Body::Earth),
                "u" => viewer.perform(Action::ToggleStreets),
                "y" => viewer.perform(Action::ToggleVegetation),
                "v" => viewer.show_system(),
                "x" => viewer.perform(Action::ToggleShadows),
                "+" | "=" => viewer.zoom_at_centre(1.0),
                "-" | "_" => viewer.zoom_at_centre(-1.0),
                "." => viewer.clock.faster(),
                "," => viewer.clock.slower(),
                digit => {
                    if let Some(body) = body_style::from_key(digit) {
                        viewer.travel_to(body);
                    }
                }
            },
            _ => {}
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, _: &ActiveEventLoop) {}

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if let (StartCause::ResumeTimeReached { .. }, Some(display)) = (cause, &self.display) {
            display.canvas.window.request_redraw();
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.look_by(delta);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(display) = &self.display
            && !matches!(event, WindowEvent::RedrawRequested)
        {
            display.canvas.window.request_redraw();
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(display) = &mut self.display {
                    display.resize(size.width, size.height);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.viewer.ui.dpi_scale = scale_factor;
            }
            WindowEvent::CursorMoved { position, .. } => self.move_cursor(position),
            WindowEvent::MouseInput { state, button, .. } => match state {
                ElementState::Pressed if self.dragging.is_none() => self.press_button(button),
                ElementState::Released if self.dragging == Some(button) => {
                    self.release_button(button);
                }
                _ => {}
            },
            WindowEvent::MouseWheel { delta, .. } => self.turn_wheel(match delta {
                MouseScrollDelta::LineDelta(_, lines) => f64::from(lines),
                MouseScrollDelta::PixelDelta(position) => position.y / PIXELS_PER_NOTCH,
            }),
            WindowEvent::Focused(true) => self.viewer.sound.focus(true),
            WindowEvent::Focused(false) => {
                self.give_mouse_back();
                self.viewer.sound.focus(false);
                self.viewer.keys = Keys::default();
                self.viewer.end_drag(false);
                self.dragging = None;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.track_movement(&event);
                if event.state.is_pressed() {
                    self.press_key(&event);
                }
                self.follow_keys(&event);
            }
            WindowEvent::RedrawRequested => {
                pace(self.last_frame, self.viewer.settings.current.rate_limit);
                let elapsed = self.last_frame.elapsed().as_secs_f64();
                let seconds = elapsed.min(0.1);
                self.last_frame = Instant::now();
                self.measure_rate(elapsed);
                let Some(display) = &mut self.display else {
                    return;
                };
                match display.draw(&mut self.viewer, seconds) {
                    Ok(()) if self.viewer.is_idle() => {
                        event_loop
                            .set_control_flow(ControlFlow::wait_duration(IDLE_FRAME_INTERVAL));
                    }
                    Ok(()) => {
                        event_loop.set_control_flow(ControlFlow::Wait);
                        display.canvas.window.request_redraw();
                    }
                    Err(failure) => self.fail(event_loop, failure),
                }
            }
            _ => {}
        }
    }
}
#[cfg(windows)]
fn with_embedded_icon(attributes: WindowAttributes) -> WindowAttributes {
    let icon = |pixels| Icon::from_resource(1, Some(PhysicalSize::new(pixels, pixels))).ok();
    attributes
        .with_window_icon(icon(32))
        .with_taskbar_icon(icon(256))
}
