use std::sync::Arc;
use std::thread;
use std::time::Duration;

use wgpu::CurrentSurfaceTexture;
use winit::window::Window;

use super::pacing::present_mode;
use crate::renderer::{Gpu, Renderer};
use crate::viewer::Viewer;

const HIDDEN_PAUSE: Duration = Duration::from_millis(50);

pub struct Canvas {
    pub window: Arc<Window>,
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub gpu: Gpu,
}

pub enum Target {
    Ready(wgpu::SurfaceTexture),
    Skipped,
    Outdated(u32, u32),
}

impl Canvas {
    pub fn settings_for(
        surface: &wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        (width, height): (u32, u32),
    ) -> Result<wgpu::SurfaceConfiguration, String> {
        let mut config = surface
            .get_default_config(adapter, width.max(1), height.max(1))
            .ok_or("A placa de vídeo não consegue desenhar nesta janela")?;
        if let Some(format) = surface
            .get_capabilities(adapter)
            .formats
            .into_iter()
            .find(wgpu::TextureFormat::has_srgb_suffix)
        {
            config.format = format;
        }
        config.present_mode = present_mode(true);
        Ok(config)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        (self.config.width, self.config.height) = (width, height);
        self.surface.configure(&self.gpu.device, &self.config);
    }

    pub fn next_target(&mut self) -> Result<Target, String> {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            thread::sleep(HIDDEN_PAUSE);
            return Ok(Target::Skipped);
        }
        Ok(match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture)
            | CurrentSurfaceTexture::Suboptimal(texture) => Target::Ready(texture),
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => {
                Target::Outdated(size.width, size.height)
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {
                thread::sleep(HIDDEN_PAUSE);
                Target::Skipped
            }
            CurrentSurfaceTexture::Validation => {
                return Err("A placa de vídeo recusou o quadro da janela".to_owned());
            }
        })
    }
}

pub struct Display {
    pub canvas: Canvas,
    pub renderer: Renderer,
}

impl Display {
    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.canvas.resize(width, height);
            self.renderer.resize(&self.canvas.gpu, width, height);
        }
    }

    pub fn draw(&mut self, viewer: &mut Viewer, seconds: f64) -> Result<(), String> {
        let wanted = present_mode(viewer.settings.current.vsync);
        if wanted != self.canvas.config.present_mode {
            self.canvas.config.present_mode = wanted;
            let (width, height) = (self.canvas.config.width, self.canvas.config.height);
            self.canvas.resize(width, height);
        }
        match self.canvas.next_target()? {
            Target::Ready(texture) => {
                let view = texture.texture.create_view(&Default::default());
                viewer.frame(&self.canvas.gpu, &mut self.renderer, &view, seconds)?;
                self.canvas.gpu.queue.present(texture);
            }
            Target::Outdated(width, height) => self.resize(width, height),
            Target::Skipped => {}
        }
        Ok(())
    }
}
