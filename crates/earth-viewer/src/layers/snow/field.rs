use std::path::Path;

use earth_core::geodesy::{Geodetic, SEMI_MINOR_AXIS_M};
use earth_core::terrain::HIGHEST_ELEVATION_M;
use earth_core::time::{CivilTime, Instant};
use earth_core::weather::{Weather, WeatherField, WeatherGrid};
use glam::DVec3;

use super::cube::{Texel, cube_faces};
use super::{BARE_BELOW_M, OPEN_WATER_BELOW};

const LONGEST_DATA_DISTANCE_S: f64 = 3.0 * 86_400.0;
const COVERED_ABOVE_M: f64 = 0.05;
const ICE_ABOVE: f64 = 0.20;
const COAST_PASSES: usize = 4;
pub(super) const BLOCK_DEG: f64 = 3.0;
pub(super) const BLOCK_COLUMNS: usize = 120;
const BLOCK_ROWS: usize = 60;
pub(super) const BLOCK_DIAGONAL_DEG: f64 = 4.5;

pub(super) struct SnowField {
    snow_depth: WeatherGrid,
    ice_concentration: WeatherGrid,
    pub(super) snow_valid_at: Instant,
    pub(super) ice_valid_at: Instant,
    pub(super) snow_attribution: String,
    pub(super) ice_attribution: String,
    pub(super) fallback_attribution: String,
    pub(super) faces: Vec<Texel>,
    degrees_to_nearest: Vec<f64>,
}

pub(super) fn parse_time(text: &str) -> Option<Instant> {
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

pub(super) fn is_current(valid_at: Instant, now: Instant) -> bool {
    (valid_at.unix_seconds - now.unix_seconds).abs() <= LONGEST_DATA_DISTANCE_S
}

impl SnowField {
    pub(super) fn is_in_sight(&self, eye: Geodetic, exaggeration: f64) -> bool {
        let horizon = |height: f64| {
            (SEMI_MINOR_AXIS_M / (SEMI_MINOR_AXIS_M + height.max(0.0)))
                .acos()
                .to_degrees()
        };
        let farthest = horizon(eye.height_m) + horizon(HIGHEST_ELEVATION_M * exaggeration);
        let column = ((eye.longitude_deg + 180.0) / BLOCK_DEG) as usize % BLOCK_COLUMNS;
        let row = (((90.0 - eye.latitude_deg) / BLOCK_DEG) as usize).min(BLOCK_ROWS - 1);
        self.degrees_to_nearest[row * BLOCK_COLUMNS + column] - BLOCK_DIAGONAL_DEG <= farthest
    }

    pub(super) fn at(&self, place: Geodetic) -> (f64, f64) {
        let sample = |grid: &WeatherGrid| {
            grid.sample(place.latitude_deg, place.longitude_deg)
                .unwrap_or(0.0)
        };
        (sample(&self.snow_depth), sample(&self.ice_concentration))
    }

    pub(super) fn open(folder: &Path) -> Result<Option<Self>, String> {
        if !folder.join("metadata.json").is_file() {
            return Ok(None);
        }
        let weather = Weather::open(folder).map_err(|error| error.to_string())?;
        let metadata = weather.metadata();
        let snow = metadata.origin(WeatherField::SnowDepth);
        let ice = metadata.origin(WeatherField::SeaIceConcentration);
        let time = |text: &str| {
            parse_time(text).ok_or_else(|| format!("Data da neve ou do gelo inválida: {text}"))
        };
        let size = (metadata.width, metadata.height);
        let snow_depth = weather.grid(WeatherField::SnowDepth);
        let land_ice = weather.grid(WeatherField::LandIce);
        let ice_concentration = weather.grid(WeatherField::SeaIceConcentration);
        let on_land = extended_past_the_coast(size, |column, row| {
            let glacier = land_ice.at(column, row).unwrap_or(0.0);
            snow_depth
                .at(column, row)
                .map(|depth| ramp(BARE_BELOW_M, COVERED_ABOVE_M, depth).max(glacier))
        });
        let at_sea = extended_past_the_coast(size, |column, row| {
            ice_concentration.at(column, row).map(|percent| {
                let fraction = percent / 100.0;
                fraction * ramp(OPEN_WATER_BELOW, ICE_ABOVE, fraction)
            })
        });
        Ok(Some(Self {
            snow_valid_at: time(snow.valid_time)?,
            ice_valid_at: time(ice.valid_time)?,
            snow_attribution: snow.attribution.to_owned(),
            ice_attribution: ice.attribution.to_owned(),
            fallback_attribution: metadata.attribution.clone(),
            faces: cube_faces(size, &on_land, &at_sea),
            degrees_to_nearest: degrees_to_nearest(size, &on_land, &at_sea),
            snow_depth: snow_depth.clone(),
            ice_concentration: ice_concentration.clone(),
        }))
    }
}

fn ramp(start: f64, end: f64, value: f64) -> f64 {
    let t = ((value - start) / (end - start)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn extended_past_the_coast(
    (width, height): (usize, usize),
    value_at: impl Fn(usize, usize) -> Option<f64>,
) -> Vec<f32> {
    let mut values: Vec<Option<f32>> = (0..width * height)
        .map(|index| value_at(index % width, index / width).map(|value| value as f32))
        .collect();
    for _ in 0..COAST_PASSES {
        let known = values.clone();
        for row in 0..height {
            let latitude = 90.0 - row as f64 * 180.0 / (height - 1) as f64;
            let across = (1.0 / latitude.to_radians().cos().max(0.01)).round() as usize;
            let across = across.min(width / 4);
            for column in 0..width {
                let index = row * width + column;
                if known[index].is_some() {
                    continue;
                }
                let neighbors = [
                    known[row * width + (column + across) % width],
                    known[row * width + (column + width - across) % width],
                    row.checked_sub(1)
                        .and_then(|above| known[above * width + column]),
                    known.get(index + width).copied().flatten(),
                ];
                let (sum, count) = neighbors
                    .into_iter()
                    .flatten()
                    .fold((0.0, 0.0), |(sum, count), value| (sum + value, count + 1.0));
                values[index] = (count > 0.0).then(|| sum / count);
            }
        }
    }
    values.into_iter().map(Option::unwrap_or_default).collect()
}

pub(super) fn degrees_to_nearest(
    (width, height): (usize, usize),
    on_land: &[f32],
    at_sea: &[f32],
) -> Vec<f64> {
    let mut is_frozen = vec![false; BLOCK_COLUMNS * BLOCK_ROWS];
    for (index, (land, sea)) in on_land.iter().zip(at_sea).enumerate() {
        if land.max(*sea) > 0.0 {
            let row = (index / width * BLOCK_ROWS / (height - 1)).min(BLOCK_ROWS - 1);
            is_frozen[row * BLOCK_COLUMNS + index % width * BLOCK_COLUMNS / width] = true;
        }
    }
    let centers: Vec<DVec3> = (0..is_frozen.len())
        .map(|index| {
            let latitude = 90.0 - ((index / BLOCK_COLUMNS) as f64 + 0.5) * BLOCK_DEG;
            let longitude = ((index % BLOCK_COLUMNS) as f64 + 0.5) * BLOCK_DEG - 180.0;
            Geodetic::new(latitude, longitude, 0.0).up()
        })
        .collect();
    centers
        .iter()
        .map(|center| {
            let closest = centers
                .iter()
                .zip(&is_frozen)
                .filter(|(_, is_frozen)| **is_frozen)
                .map(|(other, _)| center.dot(*other))
                .fold(-1.0, f64::max);
            closest.clamp(-1.0, 1.0).acos().to_degrees()
        })
        .collect()
}
