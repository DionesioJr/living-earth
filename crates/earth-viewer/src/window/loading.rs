use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::{Window, WindowId};

use super::App;
use super::backdrop::{self, Picture};
use super::display::{Canvas, Display, Target};
use crate::renderer::{Gpu, Renderer};
use crate::settings::file::user_file;
use crate::startup::cache;
use crate::startup::later;
use crate::startup::progress::{Progress, Step};
use crate::startup::screen::Screen;
use crate::viewer::Viewer;

const LOADING_FRAME: Duration = Duration::from_millis(33);

pub type Build = Box<dyn FnOnce() -> Result<Viewer, String> + Send>;

enum Message {
    Instance(wgpu::Instance),
    Device(Box<Device>),
    Renderer(Box<Renderer>),
    Viewer(Box<Viewer>),
    Failed(String),
}

struct Device {
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    screen: Screen,
}

pub struct Loading {
    window: Arc<Window>,
    sender: Sender<Message>,
    messages: Receiver<Message>,
    progress: Arc<Progress>,
    canvas: Option<(Canvas, Screen)>,
    renderer: Option<Box<Renderer>>,
    viewer: Option<Box<Viewer>>,
    started: Instant,
    next_frame: Instant,
}

pub enum Stage {
    Waiting(Option<Build>),
    Loading(Box<Loading>),
    Running(Box<App>),
}

pub struct Host {
    pub stage: Stage,
    pub failure: Option<String>,
}

fn prepare<T: 'static>(
    sender: &Sender<Message>,
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
    done: impl FnOnce(T) -> Message + Send + 'static,
) {
    let sender = sender.clone();
    later::spawn(move || {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job))
            .unwrap_or_else(|_| Err("A preparação do mapa falhou".to_owned()));
        let _ = sender.send(outcome.map_or_else(Message::Failed, done));
    });
}

fn create_instance() -> wgpu::Instance {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let vulkan = wgpu::Instance::new(descriptor);
    if pollster::block_on(vulkan.enumerate_adapters(wgpu::Backends::VULKAN)).is_empty() {
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle())
    } else {
        vulkan
    }
}

impl Loading {
    fn start(event_loop: &ActiveEventLoop, build: Build) -> Result<Self, String> {
        let attributes = Window::default_attributes()
            .with_title("Terra")
            .with_inner_size(LogicalSize::new(1280.0, 800.0));
        #[cfg(windows)]
        let attributes = super::with_embedded_icon(attributes);
        let window = event_loop
            .create_window(attributes)
            .map(Arc::new)
            .map_err(|error| format!("Não foi possível criar a janela: {error}"))?;
        let (sender, messages) = channel();
        let progress = Arc::new(Progress::default());
        let data = progress.clone();
        let build = move || {
            build().map(|mut viewer| {
                viewer.sound.start();
                viewer
            })
        };
        prepare(&sender, build, move |viewer| {
            data.finish(Step::Data);
            Message::Viewer(Box::new(viewer))
        });
        prepare(&sender, || Ok(create_instance()), Message::Instance);
        let loading = Self {
            window,
            sender,
            messages,
            progress,
            canvas: None,
            renderer: None,
            viewer: None,
            started: Instant::now(),
            next_frame: Instant::now(),
        };
        loading.paint_backdrop();
        Ok(loading)
    }

    fn receive(&mut self) -> Result<(), String> {
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Instance(instance) => self.request_device(instance)?,
                Message::Device(device) => self.open_canvas(*device),
                Message::Renderer(renderer) => self.renderer = Some(renderer),
                Message::Viewer(viewer) => self.viewer = Some(viewer),
                Message::Failed(failure) => return Err(failure),
            }
        }
        Ok(())
    }

    fn request_device(&mut self, instance: wgpu::Instance) -> Result<(), String> {
        let surface = instance
            .create_surface(self.window.clone())
            .map_err(|error| format!("Não foi possível desenhar na janela: {error}"))?;
        let size = self.window.inner_size();
        let size = (size.width, size.height);
        prepare(
            &self.sender,
            move || {
                let (gpu, adapter) = pollster::block_on(Gpu::request(&instance, Some(&surface)))?;
                if let Some(folder) = user_file().as_deref().and_then(|file| file.parent()) {
                    cache::open(&gpu.device, &adapter.get_info(), folder);
                }
                let config = Canvas::settings_for(&surface, &adapter, size)?;
                let screen = Screen::new(&gpu, config.format, (config.width, config.height))?;
                Ok(Device {
                    gpu,
                    surface,
                    config,
                    screen,
                })
            },
            |device| Message::Device(Box::new(device)),
        );
        Ok(())
    }

    fn open_canvas(&mut self, device: Device) {
        let Device {
            gpu,
            surface,
            config,
            screen,
        } = device;
        println!("Placa de vídeo: {}", gpu.adapter_name);
        surface.configure(&gpu.device, &config);
        let (format, size) = (config.format, (config.width, config.height));
        let device_gpu = gpu.clone();
        let canvas = Canvas {
            window: self.window.clone(),
            surface,
            config,
            gpu,
        };
        self.canvas = Some((canvas, screen));
        let current = self.window.inner_size();
        if (current.width, current.height) != size {
            self.resize(current.width, current.height);
        }
        self.progress.finish(Step::Device);
        let (gpu, progress) = (device_gpu, self.progress.clone());
        prepare(
            &self.sender,
            move || {
                let renderer = Renderer::essential(&gpu, format, size, &progress)?;
                cache::save();
                Ok(renderer)
            },
            |renderer| Message::Renderer(Box::new(renderer)),
        );
    }

    fn resize(&mut self, width: u32, height: u32) {
        if let Some((canvas, screen)) = &mut self.canvas
            && width > 0
            && height > 0
        {
            canvas.resize(width, height);
            screen.resize(&canvas.gpu, width, height);
        }
    }

    fn paint_backdrop(&self) {
        let picture = Picture {
            label: self.progress.label(),
            fraction: self.progress.fraction(),
        };
        backdrop::paint(&self.window, &picture);
    }

    fn draw(&mut self) -> Result<(), String> {
        let Some((canvas, screen)) = &mut self.canvas else {
            self.paint_backdrop();
            return Ok(());
        };
        match canvas.next_target()? {
            Target::Ready(texture) => {
                let view = texture.texture.create_view(&Default::default());
                screen.draw(
                    &canvas.gpu,
                    &view,
                    (canvas.config.width, canvas.config.height),
                    self.window.scale_factor(),
                    &self.progress,
                    self.started.elapsed(),
                )?;
                canvas.gpu.queue.present(texture);
            }
            Target::Outdated(width, height) => self.resize(width, height),
            Target::Skipped => {}
        }
        Ok(())
    }

    fn finished(&mut self) -> Option<App> {
        if self.viewer.is_none() || self.renderer.is_none() {
            return None;
        }
        let (canvas, _) = self.canvas.take()?;
        let renderer = *self.renderer.take()?;
        let viewer = *self.viewer.take()?;
        Some(App::new(viewer, Display { canvas, renderer }))
    }
}

impl Host {
    fn fail(&mut self, event_loop: &ActiveEventLoop, failure: String) {
        self.failure = Some(failure);
        event_loop.exit();
    }
}

impl ApplicationHandler for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Stage::Waiting(build) = &mut self.stage else {
            return;
        };
        let Some(build) = build.take() else {
            return;
        };
        match Loading::start(event_loop, build) {
            Ok(loading) => self.stage = Stage::Loading(Box::new(loading)),
            Err(failure) => self.fail(event_loop, failure),
        }
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if let Stage::Running(app) = &mut self.stage {
            app.new_events(event_loop, cause);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Stage::Loading(loading) = &mut self.stage else {
            return;
        };
        if let Err(failure) = loading.receive() {
            self.fail(event_loop, failure);
            return;
        }
        let now = Instant::now();
        if now >= loading.next_frame {
            loading.next_frame = now + LOADING_FRAME;
            loading.window.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(loading.next_frame));
        if let Some(app) = loading.finished() {
            self.stage = Stage::Running(Box::new(app));
        }
    }

    fn device_event(&mut self, event_loop: &ActiveEventLoop, device: DeviceId, event: DeviceEvent) {
        if let Stage::Running(app) = &mut self.stage {
            app.device_event(event_loop, device, event);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        match &mut self.stage {
            Stage::Running(app) => {
                app.window_event(event_loop, id, event);
                if let Some(failure) = app.failure.take() {
                    self.failure = Some(failure);
                }
            }
            Stage::Loading(loading) => match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::Resized(size) => {
                    loading.resize(size.width, size.height);
                    loading.window.request_redraw();
                }
                WindowEvent::RedrawRequested => {
                    if let Err(failure) = loading.draw() {
                        self.fail(event_loop, failure);
                    }
                }
                _ => {}
            },
            Stage::Waiting(_) => {}
        }
    }
}
