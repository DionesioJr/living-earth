use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::data_file::{DataError, inflate_exact, parse_metadata, read};
use crate::geodesy::wrap_longitude;

pub mod clouds;

const FIELD_COUNT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherField {
    Temperature,
    WindEast,
    WindNorth,
    CloudCover,
    PrecipitationRate,
    SnowDepth,
    SeaIceConcentration,
    LandIce,
    Pressure,
    RelativeHumidity,
}

impl WeatherField {
    pub const ALL: [Self; FIELD_COUNT] = [
        Self::Temperature,
        Self::WindEast,
        Self::WindNorth,
        Self::CloudCover,
        Self::PrecipitationRate,
        Self::SnowDepth,
        Self::SeaIceConcentration,
        Self::LandIce,
        Self::Pressure,
        Self::RelativeHumidity,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Temperature => "temperature",
            Self::WindEast => "wind_east",
            Self::WindNorth => "wind_north",
            Self::CloudCover => "cloud_cover",
            Self::PrecipitationRate => "precipitation_rate",
            Self::SnowDepth => "snow_depth",
            Self::SeaIceConcentration => "sea_ice_concentration",
            Self::LandIce => "land_ice",
            Self::Pressure => "pressure",
            Self::RelativeHumidity => "relative_humidity",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct FieldMetadata {
    pub file: String,
    pub unit: String,
    pub scale: f64,
    pub offset: f64,
    pub source: Option<String>,
    pub attribution: Option<String>,
    pub valid_time: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WeatherMetadata {
    pub source: String,
    pub attribution: String,
    pub valid_time: String,
    pub width: usize,
    pub height: usize,
    pub encoding: String,
    pub missing_value: i16,
    pub fields: BTreeMap<String, FieldMetadata>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldOrigin<'a> {
    pub source: &'a str,
    pub attribution: &'a str,
    pub valid_time: &'a str,
}

impl WeatherMetadata {
    fn problem(&self) -> Option<String> {
        if self.encoding != "zlib-i16le" {
            return Some(format!("codificação desconhecida: {}", self.encoding));
        }
        if self.width < 2 || self.height < 2 || self.width > 7200 || self.height > 3601 {
            return Some("dimensões da grade inválidas".to_owned());
        }
        WeatherField::ALL
            .iter()
            .find(|field| !self.fields.contains_key(field.key()))
            .map(|field| format!("campo ausente: {}", field.key()))
    }

    pub fn origin(&self, field: WeatherField) -> FieldOrigin<'_> {
        let own = &self.fields[field.key()];
        FieldOrigin {
            source: own.source.as_deref().unwrap_or(&self.source),
            attribution: own.attribution.as_deref().unwrap_or(&self.attribution),
            valid_time: own.valid_time.as_deref().unwrap_or(&self.valid_time),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WeatherGrid {
    width: usize,
    height: usize,
    stored: Vec<i16>,
    missing_value: i16,
    scale: f64,
    offset: f64,
}

impl WeatherGrid {
    fn decode(
        compressed: &[u8],
        metadata: &WeatherMetadata,
        field: &FieldMetadata,
    ) -> Result<Self, String> {
        let (width, height) = (metadata.width, metadata.height);
        let raw = inflate_exact(compressed, width * height * 2)?;
        Ok(Self {
            width,
            height,
            stored: raw
                .as_chunks()
                .0
                .iter()
                .map(|pair| i16::from_le_bytes(*pair))
                .collect(),
            missing_value: metadata.missing_value,
            scale: field.scale,
            offset: field.offset,
        })
    }

    pub fn at(&self, column: usize, row: usize) -> Option<f64> {
        let stored = self.stored[row * self.width + column];
        (stored != self.missing_value).then(|| f64::from(stored) * self.scale + self.offset)
    }

    pub fn sample(&self, latitude: f64, longitude: f64) -> Option<f64> {
        let column = (wrap_longitude(longitude) + 180.0) / 360.0 * self.width as f64;
        let row = (90.0 - latitude.clamp(-90.0, 90.0)) / 180.0 * (self.height - 1) as f64;
        let (left, top) = (column as usize, (row as usize).min(self.height - 2));
        let (u, v) = (column - left as f64, row - top as f64);
        let at = |right: usize, down: usize| self.at((left + right) % self.width, top + down);
        at(usize::from(u >= 0.5), usize::from(v >= 0.5))?;
        let corners = [
            (at(0, 0), (1.0 - u) * (1.0 - v)),
            (at(1, 0), u * (1.0 - v)),
            (at(0, 1), (1.0 - u) * v),
            (at(1, 1), u * v),
        ];
        let (sum, weight) = corners
            .iter()
            .filter_map(|(value, weight)| value.map(|known| (known, weight)))
            .fold((0.0, 0.0), |(sum, total), (value, weight)| {
                (sum + value * weight, total + weight)
            });
        Some(sum / weight)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wind {
    pub east_m_s: f64,
    pub north_m_s: f64,
}

impl Wind {
    pub fn speed_m_s(self) -> f64 {
        self.east_m_s.hypot(self.north_m_s)
    }

    pub fn blowing_from_deg(self) -> f64 {
        if self.speed_m_s() == 0.0 {
            return 0.0;
        }
        (-self.east_m_s)
            .atan2(-self.north_m_s)
            .to_degrees()
            .rem_euclid(360.0)
    }
}

pub struct Weather {
    metadata: WeatherMetadata,
    grids: [WeatherGrid; FIELD_COUNT],
}

impl Weather {
    pub fn open(folder: &Path) -> Result<Self, DataError> {
        let path = folder.join("metadata.json");
        let metadata = parse_metadata(&path, &read(&path)?, WeatherMetadata::problem)?;
        let mut grids = Vec::with_capacity(FIELD_COUNT);
        for field in WeatherField::ALL {
            let details = &metadata.fields[field.key()];
            let path = folder.join(&details.file);
            let grid = WeatherGrid::decode(&read(&path)?, &metadata, details)
                .map_err(|detail| DataError::InvalidContent { path, detail })?;
            grids.push(grid);
        }
        let mut grids: [WeatherGrid; FIELD_COUNT] =
            grids.try_into().expect("one grid is read for each field");
        let [.., snow, sea_ice, _, _, _] = &mut grids;
        for (snow_depth, ice) in snow.stored.iter_mut().zip(&sea_ice.stored) {
            if *ice != sea_ice.missing_value {
                *snow_depth = snow.missing_value;
            }
        }
        Ok(Self { metadata, grids })
    }

    pub fn metadata(&self) -> &WeatherMetadata {
        &self.metadata
    }

    pub fn grid(&self, field: WeatherField) -> &WeatherGrid {
        &self.grids[field as usize]
    }

    pub fn sample(&self, field: WeatherField, latitude: f64, longitude: f64) -> Option<f64> {
        self.grid(field).sample(latitude, longitude)
    }

    pub fn wind(&self, latitude: f64, longitude: f64) -> Option<Wind> {
        Some(Wind {
            east_m_s: self.sample(WeatherField::WindEast, latitude, longitude)?,
            north_m_s: self.sample(WeatherField::WindNorth, latitude, longitude)?,
        })
    }
}

#[cfg(test)]
mod tests;
