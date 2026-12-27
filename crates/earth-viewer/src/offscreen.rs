use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use earth_core::geodesy::Geodetic;

use crate::camera::CameraMode;
use crate::format::number;
use crate::renderer::{Gpu, Renderer};
use crate::stats;
use crate::viewer::Viewer;

const BENCHMARK_SIZES: [(u32, u32); 2] = [(1920, 1030), (960, 515)];
const BENCHMARK_FRAMES: usize = 120;
const FEWEST_FRAMES: usize = 24;
const REFRESH_INTERVAL: Duration = Duration::from_micros(16_667);
const RATE_WINDOW_SECONDS: f64 = 0.5;
const TURN_SECONDS: f64 = 4.0;
const FLIGHT_SECONDS: f64 = 15.0;
const FLIGHT_SPEED_M_S: f64 = 250.0 / 3.6;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const LOAD_TIMEOUT: Duration = Duration::from_secs(300);
const SETTLED_FRAMES: u32 = 5;

struct Offscreen {
    gpu: Gpu,
    renderer: Renderer,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl Offscreen {
    fn open(gpu: Gpu, width: u32, height: u32) -> Result<Self, String> {
        let renderer = Renderer::new(&gpu, FORMAT, width, height)?;
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Ok(Self {
            gpu,
            renderer,
            texture,
            view,
        })
    }

    fn draw(&mut self, viewer: &mut Viewer, seconds: f64) -> Result<(), String> {
        viewer.frame(&self.gpu, &mut self.renderer, &self.view, seconds)?;
        if let Some(times) = &mut self.renderer.times {
            times.discard();
        }
        wait(&self.gpu)
    }

    fn measure(
        &mut self,
        viewer: &mut Viewer,
        name: &str,
        seconds: f64,
        animate: impl Fn(&mut Viewer, f64),
    ) -> Result<(), String> {
        let mut processor = Vec::new();
        let mut total = Vec::new();
        let beginning = Instant::now();
        let (mut window_started, mut window_frames) = (Instant::now(), 0);
        while beginning.elapsed().as_secs_f64() < seconds || total.len() < FEWEST_FRAMES {
            let started = Instant::now();
            animate(viewer, beginning.elapsed().as_secs_f64());
            viewer.frame(
                &self.gpu,
                &mut self.renderer,
                &self.view,
                REFRESH_INTERVAL.as_secs_f64(),
            )?;
            processor.push(started.elapsed().as_secs_f64() * 1000.0);
            wait(&self.gpu)?;
            total.push(started.elapsed().as_secs_f64() * 1000.0);
            if let Some(times) = &mut self.renderer.times {
                times.collect(&self.gpu);
            }
            thread::sleep(REFRESH_INTERVAL.saturating_sub(started.elapsed()));
            window_frames += 1;
            let elapsed = window_started.elapsed().as_secs_f64();
            if elapsed >= RATE_WINDOW_SECONDS {
                viewer.observe_rate(f64::from(window_frames) / elapsed);
                (window_started, window_frames) = (Instant::now(), 0);
            }
        }
        let card: Vec<f64> = total
            .iter()
            .zip(&processor)
            .map(|(all, own)| all - own)
            .collect();
        let in_window = median(card).max(median(processor.clone()));
        println!("  {name}: {}", percentiles(total));
        println!(
            "    Na janela, com processador e placa ao mesmo tempo: cerca de {} ms ({} FPS)",
            number(in_window, 1),
            number(1000.0 / in_window, 1)
        );
        println!("    Processador: {}", percentiles(processor));
        if let Some(times) = &mut self.renderer.times {
            times.report();
            let (hidden, asked) = self.renderer.hidden_groups();
            println!("      grupos de prédios: {asked} conferidos, {hidden} escondidos");
        }
        println!("    {}", viewer.load_summary());
        Ok(())
    }

    fn settle(&mut self, viewer: &mut Viewer) -> Result<(), String> {
        let (width, height) = self.renderer.size();
        viewer.cursor = (width / 2.0, height / 2.0);
        let started = Instant::now();
        let mut settled = 0;
        let mut restarted = false;
        while settled < SETTLED_FRAMES || !restarted || !self.renderer.clouds_converged() {
            if settled == SETTLED_FRAMES && !restarted {
                self.renderer.restart_clouds();
                restarted = true;
            }
            if started.elapsed() > LOAD_TIMEOUT {
                return Err("O relevo demorou demais para carregar".to_owned());
            }
            self.renderer.updates_only = !viewer.is_settled();
            self.draw(viewer, 1.0)?;
            let is_drawn = viewer.is_settled() && !self.renderer.updates_only;
            settled = if is_drawn { settled + 1 } else { 0 };
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }
}

fn request_gpu() -> Result<Gpu, String> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    Ok(pollster::block_on(Gpu::request(&instance, None))?.0)
}

pub fn capture(mut viewer: Viewer, path: &Path, size: (u32, u32)) -> Result<(), String> {
    let started = Instant::now();
    let mut offscreen = Offscreen::open(request_gpu()?, size.0, size.1)?;
    offscreen.settle(&mut viewer)?;
    stats::report(started.elapsed().as_secs_f64());
    let pixels = read_pixels(&offscreen.gpu, &offscreen.texture)?;
    save(path, size, &pixels)
        .map_err(|e| format!("Não foi possível salvar {}: {e}", path.display()))?;
    println!("Imagem salva em {}", path.display());
    if !viewer.has_relief() {
        println!("Aviso: nenhum dado de relevo foi usado nesta imagem");
    }
    Ok(())
}

pub fn benchmark(mut viewer: Viewer) -> Result<(), String> {
    let gpu = request_gpu()?;
    for (width, height) in BENCHMARK_SIZES {
        let mut offscreen = Offscreen::open(gpu.clone(), width, height)?;
        offscreen.settle(&mut viewer)?;
        println!("Quadros de {width}x{height}");
        let still = BENCHMARK_FRAMES as f64 * REFRESH_INTERVAL.as_secs_f64();
        offscreen.measure(&mut viewer, "Parado", still, |_, _| {})?;
        if std::env::var_os("EARTH_STILL").is_some() {
            return Ok(());
        }
        if (width, height) == BENCHMARK_SIZES[0] && viewer.camera.mode() != CameraMode::Orbit {
            let start = viewer.camera.walker_view();
            for turn in [
                "Primeiro giro de 360 graus",
                "Segundo giro",
                "Terceiro giro",
            ] {
                offscreen.measure(&mut viewer, turn, TURN_SECONDS, |viewer, t| {
                    if let Some((eye, heading, pitch)) = start {
                        let heading = heading + 360.0 * t / TURN_SECONDS;
                        viewer.camera.place_walker(eye, heading, pitch);
                    }
                })?;
            }
            offscreen.measure(
                &mut viewer,
                "Voo a 250 km/h",
                FLIGHT_SECONDS,
                |viewer, t| {
                    if let Some((eye, heading, pitch)) = start {
                        let (sin, cos) = heading.to_radians().sin_cos();
                        let ahead = eye.enu_frame();
                        let moved = ahead.origin
                            + (ahead.north * cos + ahead.east * sin) * FLIGHT_SPEED_M_S * t;
                        let ground = Geodetic::from_ecef(moved);
                        let eye =
                            Geodetic::new(ground.latitude_deg, ground.longitude_deg, eye.height_m);
                        viewer.camera.place_walker(eye, heading, pitch);
                    }
                },
            )?;
        }
    }
    Ok(())
}

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

fn percentiles(mut times: Vec<f64>) -> String {
    times.sort_by(f64::total_cmp);
    let at = |percent: usize| number(times[(times.len() - 1) * percent / 100], 2);
    format!(
        "mediana {} ms, p95 {} ms, p99 {} ms, máximo {} ms",
        at(50),
        at(95),
        at(99),
        at(100)
    )
}

fn wait(gpu: &Gpu) -> Result<(), String> {
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .map(|_| ())
        .map_err(|error| format!("A placa de vídeo não respondeu: {error}"))
}

fn read_pixels(gpu: &Gpu, texture: &wgpu::Texture) -> Result<Vec<u8>, String> {
    let bytes_per_row = texture.width() * 4;
    debug_assert!(bytes_per_row.is_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT));
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("screenshot"),
        size: u64::from(bytes_per_row * texture.height()),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    gpu.queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    wait(gpu)?;
    let mapped = buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|error| format!("Não foi possível ler a imagem: {error}"))?;
    Ok(mapped.to_vec())
}

fn save(
    path: &Path,
    (width, height): (u32, u32),
    pixels: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(pixels)?;
    Ok(())
}
