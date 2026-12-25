use std::io::Read;
use std::ops::RangeInclusive;

use flate2::read::ZlibDecoder;

use super::SAMPLE_COUNT;
use crate::tile::{TILE_CELLS, TILE_SAMPLES, TileId};

const DECODED_BYTES: usize = SAMPLE_COUNT * 2;
const PLAUSIBLE_ELEVATIONS_M: RangeInclusive<i16> = -11_500..=9_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Heightfield {
    pub(super) samples: Vec<i16>,
    pub(super) step_m: f32,
}

impl Heightfield {
    pub fn flat() -> Self {
        Self {
            samples: vec![0; SAMPLE_COUNT],
            step_m: 1.0,
        }
    }

    pub fn from_fn(height: impl Fn(usize, usize) -> f32) -> Self {
        let heights: Vec<f32> = (0..SAMPLE_COUNT)
            .map(|index| height(index % TILE_SAMPLES, index / TILE_SAMPLES))
            .collect();
        let step_m = if heights.iter().all(|height| height.fract() == 0.0) {
            1.0
        } else {
            let largest = heights
                .iter()
                .fold(0.0_f32, |a, height| a.max(height.abs()));
            largest / f32::from(i16::MAX)
        };
        Self {
            samples: heights
                .iter()
                .map(|height| (height / step_m).round() as i16)
                .collect(),
            step_m,
        }
    }

    pub fn decode(compressed: &[u8]) -> Result<Self, String> {
        let mut raw = Vec::with_capacity(DECODED_BYTES);
        ZlibDecoder::new(compressed)
            .take(DECODED_BYTES as u64 + 1)
            .read_to_end(&mut raw)
            .map_err(|error| format!("falha ao descompactar ({error})"))?;
        if raw.len() != DECODED_BYTES {
            return Err(format!("esperados {DECODED_BYTES} bytes de amostras"));
        }
        let samples = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| i16::from_le_bytes(*pair))
            .collect::<Vec<_>>();
        if let Some(height) = samples.iter().find(|h| !PLAUSIBLE_ELEVATIONS_M.contains(h)) {
            return Err(format!("altitude impossível de {height} m"));
        }
        Ok(Self {
            samples,
            step_m: 1.0,
        })
    }

    pub fn at(&self, column: usize, row: usize) -> f32 {
        f32::from(self.samples[row * TILE_SAMPLES + column]) * self.step_m
    }

    pub fn sample(&self, column_fraction: f64, row_fraction: f64) -> f64 {
        let column = column_fraction.clamp(0.0, 1.0) * TILE_CELLS as f64;
        let row = row_fraction.clamp(0.0, 1.0) * TILE_CELLS as f64;
        let left = (column as usize).min(TILE_CELLS - 1);
        let top = (row as usize).min(TILE_CELLS - 1);
        let (u, v) = (column - left as f64, row - top as f64);
        let at = |right: usize, down: usize| f64::from(self.at(left + right, top + down));
        let (north_east, south_west) = (at(1, 0), at(0, 1));
        if u + v <= 1.0 {
            let corner = at(0, 0);
            corner + u * (north_east - corner) + v * (south_west - corner)
        } else {
            let corner = at(1, 1);
            corner + (1.0 - u) * (south_west - corner) + (1.0 - v) * (north_east - corner)
        }
    }

    pub fn range(&self) -> (f32, f32) {
        let (lowest, highest) = self
            .samples
            .iter()
            .fold((i16::MAX, i16::MIN), |(lowest, highest), sample| {
                (lowest.min(*sample), highest.max(*sample))
            });
        (
            f32::from(lowest) * self.step_m,
            f32::from(highest) * self.step_m,
        )
    }

    pub fn simplification_error(&self, columns: usize, rows: usize) -> (f64, f64) {
        let mut largest = 0.0_f32;
        let mut squares = 0.0_f64;
        for top in (0..TILE_CELLS).step_by(rows) {
            for left in (0..TILE_CELLS).step_by(columns) {
                let corner = |right: usize, down: usize| self.at(left + right, top + down);
                let north_west = corner(0, 0);
                let north_east = corner(columns, 0);
                let south_west = corner(0, rows);
                let south_east = corner(columns, rows);
                for down in 0..rows {
                    let v = down as f32 / rows as f32;
                    for right in 0..columns {
                        let u = right as f32 / columns as f32;
                        let simplified = if u + v <= 1.0 {
                            north_west
                                + u * (north_east - north_west)
                                + v * (south_west - north_west)
                        } else {
                            south_east
                                + (1.0 - u) * (south_west - south_east)
                                + (1.0 - v) * (north_east - south_east)
                        };
                        let error = (simplified - corner(right, down)).abs();
                        largest = largest.max(error);
                        squares += f64::from(error * error);
                    }
                }
            }
        }
        let typical = (squares / (TILE_CELLS * TILE_CELLS) as f64).sqrt();
        (typical, f64::from(largest))
    }

    pub(super) fn resampled(&self, own: TileId, target: TileId) -> Self {
        let (own, target) = (own.bounds(), target.bounds());
        let ratio = target.size / own.size;
        let left = (target.west - own.west) / own.size;
        let top = (own.north - target.north) / own.size;
        Self::from_fn(|column, row| {
            self.sample(
                left + ratio * column as f64 / TILE_CELLS as f64,
                top + ratio * row as f64 / TILE_CELLS as f64,
            ) as f32
        })
    }
}
