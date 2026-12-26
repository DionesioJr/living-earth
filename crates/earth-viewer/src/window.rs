mod pacing;

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use earth_core::solar::Body;
use wgpu::CurrentSurfaceTexture;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{
    ElementState, KeyEvent, MouseButton, MouseScrollDelta, StartCause, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};
#[cfg(windows)]
use winit::{
    platform::windows::{IconExtWindows, WindowAttributesExtWindows},
    window::{Icon, WindowAttributes},
};

use crate::body_style;
use crate::menu::{Action, MenuKind};
use crate::renderer::{Gpu, Renderer};
use crate::viewer::{Keys, Viewer};
use pacing::{pace, panel_key, present_mode};

const HIDDEN_PAUSE: Duration = Duration::from_millis(50);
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

struct Display {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    renderer: Renderer,
}

struct App {
    viewer: Viewer,
    display: Option<Display>,
    dragging: Option<MouseButton>,
    drag_distance: f64,
    moved_at: Instant,
    clicked: Option<(Instant, MouseButton, (f64, f64))>,
    last_frame: Instant,
    rate_started: Instant,
    rate_frames: u32,
    scrolled: f64,
    failure: Option<String>,
}

pub fn run(viewer: Viewer) -> Result<(), String> {
    let event_loop =
        EventLoop::new().map_err(|e| format!("Não foi possível abrir a janela: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        viewer,
        display: None,
        dragging: None,
        drag_distance: 0.0,
        moved_at: Instant::now(),
        clicked: None,
        last_frame: Instant::now(),
        rate_started: Instant::now(),
        rate_frames: 0,
        scrolled: 0.0,
        failure: None,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("A janela foi encerrada com erro: {e}"))?;
    app.failure.map_or(Ok(()), Err)
}

impl Display {
    fn open(event_loop: &ActiveEventLoop) -> Result<Self, String> {
        let attributes = Window::default_attributes()
            .with_title("Terra")
            .with_inner_size(LogicalSize::new(1280.0, 800.0));
        #[cfg(windows)]
        let attributes = with_embedded_icon(attributes);
        let window = event_loop
            .create_window(attributes)
            .map(Arc::new)
            .map_err(|error| format!("Não foi possível criar a janela: {error}"))?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window.clone())
            .map_err(|error| format!("Não foi possível desenhar na janela: {error}"))?;
        let (gpu, adapter) = pollster::block_on(Gpu::request(&instance, Some(&surface)))?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("A placa de vídeo não consegue desenhar nesta janela")?;
        if let Some(format) = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(wgpu::TextureFormat::has_srgb_suffix)
        {
            config.format = format;
        }
        config.present_mode = present_mode(true);
        surface.configure(&gpu.device, &config);
        let renderer = Renderer::new(&gpu, config.format, config.width, config.height)?;
        println!("Placa de vídeo: {}", gpu.adapter_name);
        Ok(Self {
            window,
            surface,
            config,
            gpu,
            renderer,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            (self.config.width, self.config.height) = (width, height);
            self.surface.configure(&self.gpu.device, &self.config);
            self.renderer.resize(&self.gpu, width, height);
        }
    }

    fn draw(&mut self, viewer: &mut Viewer, seconds: f64) -> Result<(), String> {
        let wanted = present_mode(viewer.settings.current.vsync);
        if wanted != self.config.present_mode {
            self.config.present_mode = wanted;
            self.surface.configure(&self.gpu.device, &self.config);
        }
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            thread::sleep(HIDDEN_PAUSE);
            return Ok(());
        }
        let texture = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture)
            | CurrentSurfaceTexture::Suboptimal(texture) => texture,
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => {
                self.resize(size.width, size.height);
                return Ok(());
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {
                thread::sleep(HIDDEN_PAUSE);
                return Ok(());
            }
            CurrentSurfaceTexture::Validation => {
                return Err("A placa de vídeo recusou o quadro da janela".to_owned());
            }
        };
        let view = texture.texture.create_view(&Default::default());
        viewer.frame(&self.gpu, &mut self.renderer, &view, seconds)?;
        self.gpu.queue.present(texture);
        Ok(())
    }
}

impl App {
    fn fail(&mut self, event_loop: &ActiveEventLoop, failure: String) {
        self.failure = Some(failure);
        event_loop.exit();
    }

    fn move_cursor(&mut self, position: PhysicalPosition<f64>) {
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

    fn track_movement(&mut self, event: &KeyEvent) {
        let is_down = event.state.is_pressed()
            && self.viewer.menu.is_none()
            && self.viewer.ui.panel.is_none();
        let keys = &mut self.viewer.keys;
        match event.physical_key {
            PhysicalKey::Code(KeyCode::KeyW) => keys.forward = is_down,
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

    fn measure_rate(&mut self, frame_seconds: f64) {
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

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.display.is_some() {
            return;
        }
        match Display::open(event_loop) {
            Ok(display) => {
                self.viewer.ui.dpi_scale = display.window.scale_factor();
                let (width, height) = display.renderer.size();
                self.viewer.cursor = (width / 2.0, height / 2.0);
                display.window.request_redraw();
                self.display = Some(display);
            }
            Err(failure) => self.fail(event_loop, failure),
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if let (StartCause::ResumeTimeReached { .. }, Some(display)) = (cause, &self.display) {
            display.window.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(display) = &self.display
            && !matches!(event, WindowEvent::RedrawRequested)
        {
            display.window.request_redraw();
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
            WindowEvent::Focused(false) => {
                self.viewer.keys = Keys::default();
                self.viewer.end_drag(false);
                self.dragging = None;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.track_movement(&event);
                if event.state.is_pressed() {
                    self.press_key(&event);
                }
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
                    Ok(()) => display.window.request_redraw(),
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
