mod cube;
mod field;
mod texture;

use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use earth_core::geodesy::Geodetic;
use earth_core::time::Instant;
use glam::Vec4;

use crate::format;
use field::{SnowField, is_current};
pub use texture::SnowTexture;

const BARE_BELOW_M: f64 = 0.01;
const OPEN_WATER_BELOW: f64 = 0.10;

pub struct SnowData {
    field: Option<SnowField>,
    incoming: Receiver<Result<Option<SnowField>, String>>,
    is_loading: bool,
    pub problem: Option<String>,
}

pub struct SnowFrame<'a> {
    field: &'a SnowField,
    amounts: Vec4,
}

impl SnowData {
    pub fn start(data: &Path) -> Self {
        let (sender, incoming) = channel();
        let folder = data.join("weather/current");
        thread::spawn(move || {
            let _ = sender.send(SnowField::open(&folder));
        });
        Self {
            field: None,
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
            Ok(Ok(field)) => self.field = field,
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
        eye: Geodetic,
        exaggeration: f64,
        shows_sea_surface: bool,
    ) -> Option<SnowFrame<'_>> {
        let field = self
            .field
            .as_ref()
            .filter(|field| field.is_in_sight(eye, exaggeration))?;
        let shows_snow = is_current(field.snow_valid_at, now);
        let shows_ice = is_current(field.ice_valid_at, now) && shows_sea_surface;
        let amount = |shows: bool| f32::from(u8::from(shows));
        (shows_snow || shows_ice).then_some(SnowFrame {
            field,
            amounts: Vec4::new(amount(shows_snow), amount(shows_ice), 0.0, 0.0),
        })
    }

    pub fn status(
        &self,
        now: Instant,
        focus: Geodetic,
        eye: Geodetic,
        exaggeration: f64,
    ) -> Vec<(String, bool)> {
        let Some(field) = &self.field else {
            return Vec::new();
        };
        let is_in_sight = field.is_in_sight(eye, exaggeration);
        let (depth, percent) = field.at(focus);
        let mut lines = Vec::new();
        if is_in_sight || depth >= BARE_BELOW_M {
            let valid = date_text(field.snow_valid_at);
            lines.push(if !is_current(field.snow_valid_at, now) {
                let text = format!("Neve escondida: o dado é de {valid}, a mais de 3 dias");
                (text, true)
            } else if depth >= BARE_BELOW_M {
                let centimetres = format::number(depth * 100.0, 0);
                let text = format!("Neve: {centimetres} cm aqui, previsão NOAA de {valid}");
                (text, false)
            } else {
                (format!("Neve: previsão NOAA de {valid}"), false)
            });
        }
        if is_in_sight || percent >= OPEN_WATER_BELOW * 100.0 {
            let valid = date_text(field.ice_valid_at);
            lines.push(if !is_current(field.ice_valid_at, now) {
                let text = format!("Gelo no mar escondido: o dado é de {valid}, a mais de 3 dias");
                (text, true)
            } else {
                let here = if percent >= OPEN_WATER_BELOW * 100.0 {
                    format!("{}% aqui, ", format::number(percent, 0))
                } else {
                    String::new()
                };
                let text =
                    format!("Gelo no mar: {here}satélite OSI SAF de {valid}, NOAA onde falta");
                (text, false)
            });
        }
        lines
    }

    pub fn attributions(
        &self,
        now: Instant,
        focus: Geodetic,
        eye: Geodetic,
        exaggeration: f64,
    ) -> Vec<&str> {
        let Some(field) = &self.field else {
            return Vec::new();
        };
        let is_in_sight = field.is_in_sight(eye, exaggeration);
        let (depth, percent) = field.at(focus);
        let mut credits = Vec::new();
        if is_current(field.snow_valid_at, now) && (is_in_sight || depth >= BARE_BELOW_M) {
            credits.push(field.snow_attribution.as_str());
        }
        if is_current(field.ice_valid_at, now)
            && (is_in_sight || percent >= OPEN_WATER_BELOW * 100.0)
        {
            credits.push(&field.ice_attribution);
            credits.push(&field.fallback_attribution);
        }
        credits
    }
}

impl SnowFrame<'_> {
    pub fn amounts(&self) -> Vec4 {
        self.amounts
    }
}

fn date_text(instant: Instant) -> String {
    let civil = instant.civil();
    format!("{:02}/{:02}/{}", civil.day, civil.month, civil.year)
}

#[cfg(test)]
mod tests;
