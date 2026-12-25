mod ocean;

use std::f64::consts::TAU;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use earth_core::data_file::DataError;
use earth_core::geodesy::Geodetic;
use earth_core::water_layer::{WaterAtlas, WaterImage, WaterName};
use earth_core::waves::{
    CASCADE_LENGTHS_M, WAVE_COUNT, pierson_moskowitz_significant_height_m, pierson_moskowitz_waves,
};
use glam::{DVec3, Vec4};

use self::ocean::{Ocean, SeaSurface};

use super::terrain::TerrainLayer;
use super::tiles::{TileBatch, tile_pipeline};
use super::weather::WeatherData;
use super::{PipelineFactory, SurfaceKind};
use crate::format;
use crate::names::{NameStyle, NamedPoint};
use crate::renderer::Gpu;

pub use self::ocean::Waves;

pub const CREDIT: &str =
    "Ondas simuladas a partir do FFT-Ocean, (c) 2020 Ivan Pensionerov, licença MIT";

const WAVES_SEEN_BELOW_M: f64 = 3_000.0;
const WAVES_SIMULATED_BELOW_M: f64 = 20_000.0;
const FINE_WAVES_FROM_REACH: f64 = 0.75;
const TIME_LOOP_S: f64 = 1_000.0;
const WIND_STEP_M_S: f64 = 0.25;
const WIND_STEP_DEG: f64 = 5.0;
const ANCHOR_DEGREES: f64 = 0.25;
const FARTHEST_NAME_M: f64 = 4.0e7;
const REACH_PER_RANK: f64 = 0.55;

pub struct WaterData {
    pub atlas: Arc<WaterAtlas>,
    weather: WeatherData,
    seconds: f64,
    elapsed: f64,
    names: Vec<NamedPoint>,
    incoming_names: Receiver<Vec<WaterName>>,
}

pub struct SeaState {
    pub line: String,
    pub attribution: String,
}

impl WaterData {
    pub fn open(data: &Path) -> Result<Self, DataError> {
        let atlas = WaterAtlas::open(
            &data.join("rivers"),
            &data.join("water"),
            &data.join("regions"),
        )?;
        let atlas = Arc::new(atlas);
        let (sender, incoming_names) = channel();
        let reader = atlas.clone();
        thread::spawn(move || sender.send(reader.names()));
        Ok(Self {
            names: Vec::new(),
            incoming_names,
            atlas,
            weather: WeatherData::open(&data.join("weather/current"))?,
            seconds: 0.0,
            elapsed: 0.0,
        })
    }

    pub fn names(&self) -> &[NamedPoint] {
        &self.names
    }

    pub fn advance(&mut self, seconds: f64) {
        if let Ok(names) = self.incoming_names.try_recv() {
            self.names = names.into_iter().map(water_name).collect();
        }
        self.seconds += seconds;
        self.elapsed = seconds;
    }

    pub fn is_animated(&self, eye: Geodetic) -> bool {
        eye.height_m < WAVES_SEEN_BELOW_M
    }

    pub fn waves(&self, eye: Geodetic, eye_ecef: DVec3, reach: f64) -> Waves {
        let Some((wind, _, _)) = self.weather.wind(eye.latitude_deg, eye.longitude_deg) else {
            return Waves::default();
        };
        let snap = |value: f64, step: f64| (value / step).round() * step;
        let anchor = Geodetic::new(
            snap(eye.latitude_deg, ANCHOR_DEGREES),
            snap(eye.longitude_deg, ANCHOR_DEGREES),
            0.0,
        );
        let frame = anchor.enu_frame();
        let offset = eye_ecef - frame.origin;
        let sway = pierson_moskowitz_waves(wind.speed_m_s(), wind.blowing_from_deg());
        let vectors = sway.map_or([Vec4::ZERO; WAVE_COUNT], |waves| {
            waves.map(|wave| {
                let (sin, cos) = wave.toward_deg.to_radians().sin_cos();
                let number = TAU / wave.length_m;
                let vector = (frame.east * sin + frame.north * cos) * number;
                let phase =
                    (vector.dot(offset) - number * wave.speed_m_s * self.seconds).rem_euclid(TAU);
                vector.as_vec3().extend(phase as f32)
            })
        });
        let sea = SeaSurface {
            wind_speed_m_s: snap(wind.speed_m_s(), WIND_STEP_M_S) as f32,
            wind_from_deg: snap(wind.blowing_from_deg(), WIND_STEP_DEG) as f32,
            east: frame.east.as_vec3(),
            north: frame.north.as_vec3(),
            offsets: CASCADE_LENGTHS_M.map(|length| {
                [frame.east, frame.north]
                    .map(|axis| (axis.dot(offset) / length).rem_euclid(1.0) as f32)
            }),
            elapsed: self.elapsed as f32,
            cascades: if reach < FINE_WAVES_FROM_REACH { 2 } else { 3 },
        };
        Waves {
            vectors,
            amplitude_m: sway.map_or(0.0, |waves| (waves[0].height_m / 2.0) as f32),
            sea: (eye.height_m < WAVES_SIMULATED_BELOW_M).then_some(sea),
            time: (self.seconds % TIME_LOOP_S) as f32,
        }
    }

    pub fn sea_state(&self, latitude: f64, longitude: f64) -> Option<SeaState> {
        let (wind, valid_time, attribution) = self.weather.wind(latitude, longitude)?;
        let speed = wind.speed_m_s();
        let height = format::number(pierson_moskowitz_significant_height_m(speed), 1);
        let speed = format::number(speed * 3.6, 0);
        let when = valid_time.replace('T', " ").replace(":00Z", " UTC");
        Some(SeaState {
            line: format!(
                "Ondas: cerca de {height} m, estimadas pelo vento de {speed} km/h (previsão para {when})"
            ),
            attribution: attribution.to_owned(),
        })
    }
}

fn water_name(water: WaterName) -> NamedPoint {
    let (priority, reach_m) = if water.is_regional {
        (8, (water.length_m * 10.0).clamp(3_000.0, 60_000.0))
    } else {
        let priority = water.rank + 3;
        (
            priority,
            FARTHEST_NAME_M * REACH_PER_RANK.powi(priority as i32),
        )
    };
    NamedPoint::new(
        &water.name,
        water.point,
        priority,
        reach_m,
        NameStyle::Water,
    )
}

impl Gpu {
    pub fn water_texture(&self, image: &WaterImage) -> wgpu::TextureView {
        let side = image.size as u32;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tile water"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            mip_level_count: image.mips.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: wgpu::TextureFormat::Rg8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, texels) in (0_u32..).zip(&image.mips) {
            let side = side >> level;
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                texels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 2),
                    rows_per_image: Some(side),
                },
                wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
            );
        }
        texture.create_view(&Default::default())
    }
}

pub struct WaterLayer {
    pipeline: wgpu::RenderPipeline,
    terrain: TerrainLayer,
    ocean: Ocean,
}

impl WaterLayer {
    pub fn new(factory: &PipelineFactory, gpu: &Gpu, globals: &wgpu::BindGroupLayout) -> Self {
        let source = concat!(
            include_str!("../shaders/tile.wgsl"),
            include_str!("../shaders/water_surface.wgsl"),
            include_str!("../shaders/ocean_surface.wgsl"),
            include_str!("../shaders/inland_water.wgsl"),
            include_str!("../shaders/sea.wgsl")
        );
        let ocean = Ocean::new(gpu);
        let layouts = [Some(globals), Some(&gpu.tile_layout), Some(&ocean.layout)];
        let with_ocean = PipelineFactory {
            device: factory.device,
            format: factory.format,
            globals_layout: factory.globals_layout.clone(),
            globals_size: factory.globals_size,
            casts: false,
            space_layout: factory.space_layout.clone(),
            tile_layout: factory
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("sea"),
                    bind_group_layouts: &layouts,
                    immediate_size: 0,
                }),
        };
        Self {
            pipeline: tile_pipeline(&with_ocean, source, SurfaceKind::Overlay),
            terrain: TerrainLayer::new(&with_ocean),
            ocean,
        }
    }

    pub fn prepare(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, waves: &Waves) {
        self.ocean.prepare(gpu, encoder, waves);
    }

    pub fn draw_ground(&self, pass: &mut wgpu::RenderPass, batch: &TileBatch) {
        pass.set_bind_group(2, &self.ocean.group, &[]);
        self.terrain.draw(pass, batch);
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass, batch: &TileBatch) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(2, &self.ocean.group, &[]);
        batch.draw_ocean(pass);
    }
}
