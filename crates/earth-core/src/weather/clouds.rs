mod column;

use std::path::Path;

use serde::Deserialize;

pub use column::{Column, Genus, Layer, Sounding, column};

use crate::data_file::{DataError, inflate_exact, parse_metadata, read};
use crate::geodesy::wrap_longitude;
use crate::time::{CivilTime, Instant};

pub const MARGIN_S: f64 = 3.0 * 3600.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudField {
    LowCover,
    MiddleCover,
    HighCover,
    ConvectiveCover,
    Cape,
    LiftedIndex,
    RainRoot,
    Ceiling,
    LowBase,
    LowTop,
    ConvectiveBase,
    ConvectiveTop,
    MiddleBase,
    MiddleTop,
    HighBase,
    HighTop,
    WindEast850,
    WindNorth850,
    WindEast500,
    WindNorth500,
    WindEast250,
    WindNorth250,
    Height850,
    Height500,
    Height250,
}

const KEYS: [(CloudField, &str); 25] = [
    (CloudField::LowCover, "low_cover"),
    (CloudField::MiddleCover, "middle_cover"),
    (CloudField::HighCover, "high_cover"),
    (CloudField::ConvectiveCover, "convective_cover"),
    (CloudField::Cape, "cape"),
    (CloudField::LiftedIndex, "lifted_index"),
    (CloudField::RainRoot, "rain_root"),
    (CloudField::Ceiling, "ceiling"),
    (CloudField::LowBase, "low_base"),
    (CloudField::LowTop, "low_top"),
    (CloudField::ConvectiveBase, "convective_base"),
    (CloudField::ConvectiveTop, "convective_top"),
    (CloudField::MiddleBase, "middle_base"),
    (CloudField::MiddleTop, "middle_top"),
    (CloudField::HighBase, "high_base"),
    (CloudField::HighTop, "high_top"),
    (CloudField::WindEast850, "wind_east_850"),
    (CloudField::WindNorth850, "wind_north_850"),
    (CloudField::WindEast500, "wind_east_500"),
    (CloudField::WindNorth500, "wind_north_500"),
    (CloudField::WindEast250, "wind_east_250"),
    (CloudField::WindNorth250, "wind_north_250"),
    (CloudField::Height850, "height_850"),
    (CloudField::Height500, "height_500"),
    (CloudField::Height250, "height_250"),
];

#[derive(Deserialize)]
struct Metadata {
    attribution: String,
    encoding: String,
    missing_value: u8,
    steps: Vec<StepMetadata>,
    fields: Vec<FieldMetadata>,
}

#[derive(Deserialize)]
struct StepMetadata {
    file: String,
    valid_time: String,
}

#[derive(Deserialize)]
struct FieldMetadata {
    name: String,
    width: usize,
    height: usize,
    scale: f64,
    offset: f64,
}

#[derive(Clone, Copy)]
struct Grid {
    start: usize,
    width: usize,
    height: usize,
    scale: f64,
    offset: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub first: usize,
    pub second: usize,
    pub part: f64,
}

pub struct CloudForecast {
    attribution: String,
    missing_value: u8,
    times: Vec<Instant>,
    steps: Vec<Vec<u8>>,
    grids: [Grid; 25],
}

impl Metadata {
    fn problem(&self) -> Option<String> {
        if self.encoding != "zlib-u8" {
            return Some(format!("codificação desconhecida: {}", self.encoding));
        }
        if self.steps.is_empty() {
            return Some("previsão sem nenhum horário".to_owned());
        }
        let size_is_valid = |field: &FieldMetadata| {
            (2..=1440).contains(&field.width) && (2..=721).contains(&field.height)
        };
        if !self.fields.iter().all(size_is_valid) {
            return Some("dimensões da grade inválidas".to_owned());
        }
        KEYS.iter()
            .find(|(_, key)| !self.fields.iter().any(|field| field.name == *key))
            .map(|(_, key)| format!("campo ausente: {key}"))
    }
}

impl CloudForecast {
    pub fn open(folder: &Path) -> Result<Self, DataError> {
        let path = folder.join("metadata.json");
        let metadata: Metadata = parse_metadata(&path, &read(&path)?, Metadata::problem)?;
        let mut grids = [Grid {
            start: 0,
            width: 2,
            height: 2,
            scale: 1.0,
            offset: 0.0,
        }; 25];
        let mut length = 0;
        for field in &metadata.fields {
            if let Some((key, _)) = KEYS.iter().find(|(_, name)| *name == field.name) {
                grids[*key as usize] = Grid {
                    start: length,
                    width: field.width,
                    height: field.height,
                    scale: field.scale,
                    offset: field.offset,
                };
            }
            length += field.width * field.height;
        }
        let invalid = |path, detail| DataError::InvalidContent { path, detail };
        let mut times = Vec::with_capacity(metadata.steps.len());
        let mut steps = Vec::with_capacity(metadata.steps.len());
        for step in &metadata.steps {
            let time = parse_time(&step.valid_time)
                .filter(|time| {
                    times
                        .last()
                        .is_none_or(|before: &Instant| before.unix_seconds < time.unix_seconds)
                })
                .ok_or_else(|| {
                    invalid(
                        path.clone(),
                        format!("horário inválido: {}", step.valid_time),
                    )
                })?;
            let file = folder.join(&step.file);
            let raw =
                inflate_exact(&read(&file)?, length).map_err(|detail| invalid(file, detail))?;
            times.push(time);
            steps.push(raw);
        }
        Ok(Self {
            attribution: metadata.attribution,
            missing_value: metadata.missing_value,
            times,
            steps,
            grids,
        })
    }

    pub fn attribution(&self) -> &str {
        &self.attribution
    }

    pub fn first_time(&self) -> Instant {
        self.times[0]
    }

    pub fn last_time(&self) -> Instant {
        self.times[self.times.len() - 1]
    }

    pub fn moment(&self, now: Instant) -> Option<Moment> {
        let seconds = now.unix_seconds;
        if seconds < self.first_time().unix_seconds - MARGIN_S
            || seconds > self.last_time().unix_seconds + MARGIN_S
        {
            return None;
        }
        let last = self.times.len() - 1;
        let after = self
            .times
            .partition_point(|time| time.unix_seconds <= seconds);
        let first = after.saturating_sub(1);
        let second = after.min(last);
        let span = self.times[second].unix_seconds - self.times[first].unix_seconds;
        let part = if span > 0.0 {
            ((seconds - self.times[first].unix_seconds) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Some(Moment {
            first,
            second,
            part,
        })
    }

    pub fn sample_step(
        &self,
        field: CloudField,
        step: usize,
        latitude: f64,
        longitude: f64,
    ) -> Option<f64> {
        let grid = self.grids[field as usize];
        let column = (wrap_longitude(longitude) + 180.0) / 360.0 * grid.width as f64;
        let row = (90.0 - latitude.clamp(-90.0, 90.0)) / 180.0 * (grid.height - 1) as f64;
        let (left, top) = (column as usize, (row as usize).min(grid.height - 2));
        let (u, v) = (column - left as f64, row - top as f64);
        let corners = [
            (0, 0, (1.0 - u) * (1.0 - v)),
            (1, 0, u * (1.0 - v)),
            (0, 1, (1.0 - u) * v),
            (1, 1, u * v),
        ];
        let (sum, weight) = corners
            .into_iter()
            .filter_map(|(right, down, weight)| {
                let index = (top + down) * grid.width + (left + right) % grid.width;
                let stored = self.steps[step][grid.start + index];
                (stored != self.missing_value)
                    .then(|| (f64::from(stored) * grid.scale + grid.offset, weight))
            })
            .fold((0.0, 0.0), |(sum, total), (value, weight)| {
                (sum + value * weight, total + weight)
            });
        (weight > 1e-6).then(|| sum / weight)
    }

    pub fn sounding(&self, step: usize, latitude: f64, longitude: f64) -> Sounding {
        let at = |field| self.sample_step(field, step, latitude, longitude);
        let cover = |field| at(field).unwrap_or(0.0) / 100.0;
        Sounding {
            low_cover: cover(CloudField::LowCover),
            middle_cover: cover(CloudField::MiddleCover),
            high_cover: cover(CloudField::HighCover),
            convective_cover: cover(CloudField::ConvectiveCover),
            cape: at(CloudField::Cape).unwrap_or(0.0),
            lifted_index: at(CloudField::LiftedIndex).unwrap_or(5.0),
            rain_mm_h: at(CloudField::RainRoot).map_or(0.0, |root| root * root),
            ceiling_m: at(CloudField::Ceiling),
            low_base_m: at(CloudField::LowBase),
            low_top_m: at(CloudField::LowTop),
            convective_base_m: at(CloudField::ConvectiveBase),
            convective_top_m: at(CloudField::ConvectiveTop),
            middle_base_m: at(CloudField::MiddleBase),
            middle_top_m: at(CloudField::MiddleTop),
            high_base_m: at(CloudField::HighBase),
            high_top_m: at(CloudField::HighTop),
        }
    }

    pub fn column(&self, moment: Moment, latitude: f64, longitude: f64) -> Column {
        let at = |step| column(&self.sounding(step, latitude, longitude));
        at(moment.first).blend(&at(moment.second), moment.part)
    }
}

pub fn parse_time(text: &str) -> Option<Instant> {
    let fields: Vec<u32> = text
        .strip_suffix('Z')?
        .split(['-', 'T', ':'])
        .map(|field| field.parse().ok())
        .collect::<Option<_>>()?;
    let [year, month, day, hour, minute, _] = fields[..] else {
        return None;
    };
    let civil = CivilTime {
        year: i64::from(year),
        month,
        day,
        hour,
        minute,
    };
    let instant = Instant::from_civil(civil);
    ((1..=12).contains(&month) && instant.civil() == civil).then_some(instant)
}

#[cfg(test)]
mod tests;
