#[cfg(test)]
mod coverage;
mod gpu;
mod ground;
mod history;
mod maps;
mod noise;
mod patterns;
mod pipelines;
mod renderer;
mod shade;
mod shadow_pass;
mod status;
mod uniform;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use earth_core::geodesy::Geodetic;
use earth_core::time::Instant;
use earth_core::weather::clouds::{CloudField, CloudForecast, Moment};
use glam::DVec3;

pub use renderer::{CloudLayer, CloudScene};
pub use shade::CloudShade;

pub const CREDIT: &str = "Nuvens em volume: ruído adaptado de TileableVolumeNoise (MIT, Sébastien Hillaire), método de Schneider e Hillaire; ruído azul de Christoph Peters (CC0)";

const FOLDER_VARIABLE: &str = "EARTH_CLOUDS";
const PLACEMENT_SIDE: usize = 1024;
const BILLOW_SIDE: usize = 128;
const EROSION_SIDE: usize = 64;
const REDUCED_BELOW_REACH: f64 = 0.75;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CloudDetail {
    Simple,
    Normal,
    #[default]
    Complete,
}

struct Noises {
    placement: Vec<[u8; 4]>,
    sheets: Vec<[u8; 4]>,
    billows: Vec<[u8; 4]>,
    erosion: Vec<[u8; 4]>,
}

struct Sky {
    forecast: CloudForecast,
    ground: Vec<f64>,
    noises: Noises,
}

impl Noises {
    fn generate() -> Self {
        Self {
            placement: patterns::placement(PLACEMENT_SIDE),
            sheets: patterns::sheets(PLACEMENT_SIDE),
            billows: noise::billow_volume(BILLOW_SIDE),
            erosion: noise::erosion_volume(EROSION_SIDE),
        }
    }
}

pub struct CloudData {
    sky: Option<Box<Sky>>,
    incoming: Receiver<Result<Option<Box<Sky>>, String>>,
    is_loading: bool,
    pub problem: Option<String>,
}

pub struct CloudFrame<'a> {
    sky: &'a Sky,
    moment: Moment,
    seconds: f64,
    eye: DVec3,
    exaggeration: f64,
    detail: CloudDetail,
}

impl CloudFrame<'_> {
    pub fn overcast_over(&self, place: &Geodetic) -> f64 {
        let column = self
            .sky
            .forecast
            .column(self.moment, place.latitude_deg, place.longitude_deg);
        let open = (1.0 - column.low.cover)
            * (1.0 - column.middle.cover)
            * (1.0 - 0.3 * column.high.cover);
        (1.0 - open).clamp(0.0, 1.0).powi(2)
    }

    fn low_wind(&self, place: &Geodetic) -> DVec3 {
        let speed = |field: CloudField| {
            let at = |step: usize| {
                self.sky
                    .forecast
                    .sample_step(field, step, place.latitude_deg, place.longitude_deg)
                    .unwrap_or(0.0)
            };
            let (first, second) = (at(self.moment.first), at(self.moment.second));
            first + (second - first) * self.moment.part
        };
        let frame = place.enu_frame();
        frame.east * speed(CloudField::WindEast850) + frame.north * speed(CloudField::WindNorth850)
    }
}

impl CloudDetail {
    fn within(self, reach: f64) -> Self {
        if reach >= REDUCED_BELOW_REACH {
            return self;
        }
        match self {
            Self::Complete => Self::Normal,
            _ => Self::Simple,
        }
    }
}

impl Sky {
    fn open(data: &Path) -> Result<Option<Box<Self>>, String> {
        let folder = std::env::var_os(FOLDER_VARIABLE)
            .map_or_else(|| data.join("weather/clouds"), PathBuf::from);
        if !folder.join("metadata.json").is_file() {
            return Ok(None);
        }
        let forecast = CloudForecast::open(&folder).map_err(|error| error.to_string())?;
        let ground = ground::smooth_ground(&data.join("terrain"))?;
        Ok(Some(Box::new(Self {
            forecast,
            ground,
            noises: Noises::generate(),
        })))
    }
}

impl CloudData {
    pub fn start(data: &Path) -> Self {
        let (sender, incoming) = channel();
        let data = data.to_path_buf();
        thread::spawn(move || {
            let _ = sender.send(Sky::open(&data));
        });
        Self {
            sky: None,
            incoming,
            is_loading: true,
            problem: None,
        }
    }

    pub fn receive(&mut self) {
        if !self.is_loading {
            return;
        }
        match self.incoming.try_recv() {
            Ok(Ok(sky)) => self.sky = sky,
            Ok(Err(problem)) => self.problem = Some(problem),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {}
        }
        self.is_loading = false;
    }

    pub fn is_loading(&self) -> bool {
        self.is_loading
    }

    pub fn frame(
        &self,
        now: Instant,
        eye: DVec3,
        exaggeration: f64,
        reach: f64,
        detail: CloudDetail,
    ) -> Option<CloudFrame<'_>> {
        let sky = self.sky.as_deref()?;
        Some(CloudFrame {
            sky,
            moment: sky.forecast.moment(now)?,
            seconds: now.unix_seconds,
            eye,
            exaggeration,
            detail: detail.within(reach),
        })
    }

    pub fn attribution(&self, now: Instant) -> Option<&str> {
        let sky = self.sky.as_deref()?;
        sky.forecast.moment(now)?;
        Some(sky.forecast.attribution())
    }

    pub fn status(&self, now: Instant, latitude: f64, longitude: f64) -> Option<(String, bool)> {
        if self.is_loading {
            return None;
        }
        let Some(sky) = self.sky.as_deref() else {
            let text = "Nuvens: sem previsão salva. Baixe com: uv run pipelines/weather/update.py"
                .to_owned();
            return Some((text, true));
        };
        Some(status::text(&sky.forecast, now, latitude, longitude))
    }
}

#[cfg(test)]
mod tests;
