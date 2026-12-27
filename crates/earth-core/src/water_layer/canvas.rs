use super::area::Area;
use super::mouths::Mouths;
use super::{SEA_UNKNOWN, WATER_TEXELS, WaterImage};
use crate::geodesy::SEMI_MAJOR_AXIS_M;
use crate::tile::{TILE_CELLS, TileBounds};
use crate::vector_tiles::LongitudeLatitude;
use crate::water::{WaterClass, WaterMask};

const SEA_OCEAN: u8 = 255;
const SEA_ENCLOSED: u8 = 128;
const SEA_LAND: u8 = 0;
const SUB_ROWS: usize = 4;

pub(super) struct Canvas {
    pub(super) bounds: TileBounds,
    pub(super) texel_m: f64,
    pub(super) inland: Vec<f32>,
    surfaces: Vec<f32>,
}

impl Canvas {
    pub(super) fn new(bounds: TileBounds) -> Self {
        let middle = bounds.latitude(0.5).to_radians().cos().max(0.05);
        let north_south = bounds.size.to_radians() * SEMI_MAJOR_AXIS_M / WATER_TEXELS as f64;
        Self {
            bounds,
            texel_m: north_south * middle.sqrt(),
            inland: vec![0.0; WATER_TEXELS * WATER_TEXELS],
            surfaces: vec![0.0; WATER_TEXELS * WATER_TEXELS],
        }
    }

    fn texel(&self, [longitude, latitude]: LongitudeLatitude) -> (f64, f64) {
        let scale = WATER_TEXELS as f64 / self.bounds.size;
        (
            (longitude - self.bounds.west) * scale,
            (self.bounds.north - latitude) * scale,
        )
    }

    pub(super) fn clear(&mut self, area: Area) {
        let (left, top) = self.texel([area.west, area.north]);
        let (right, bottom) = self.texel([area.east, area.south]);
        let span = |start: f64, end: f64| {
            let clamp = |value: f64| value.round().clamp(0.0, WATER_TEXELS as f64) as usize;
            clamp(start)..clamp(end)
        };
        for row in span(top, bottom) {
            for column in span(left, right) {
                self.inland[row * WATER_TEXELS + column] = 0.0;
            }
        }
    }

    pub(super) fn fill(&mut self, rings: &[Vec<LongitudeLatitude>]) {
        let lines = WATER_TEXELS * SUB_ROWS;
        let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); lines];
        for ring in rings {
            for pair in ring.windows(2) {
                let (start, end) = (self.texel(pair[0]), self.texel(pair[1]));
                let (high, low) = if start.1 <= end.1 {
                    (start, end)
                } else {
                    (end, start)
                };
                let line_of =
                    |y: f64| (y * SUB_ROWS as f64 - 0.5).ceil().clamp(0.0, lines as f64) as usize;
                let first = line_of(high.1);
                for (line, found) in (first..).zip(&mut crossings[first..line_of(low.1)]) {
                    let y = (line as f64 + 0.5) / SUB_ROWS as f64;
                    let along = (y - high.1) / (low.1 - high.1);
                    found.push(high.0 + (low.0 - high.0) * along);
                }
            }
        }
        for (line, found) in crossings.iter_mut().enumerate() {
            found.sort_by(f64::total_cmp);
            let row = line / SUB_ROWS * WATER_TEXELS;
            for span in found.as_chunks::<2>().0 {
                let start = span[0].clamp(0.0, WATER_TEXELS as f64);
                let end = span[1].clamp(0.0, WATER_TEXELS as f64);
                for column in start as usize..(end.ceil() as usize) {
                    let covered = end.min(column as f64 + 1.0) - start.max(column as f64);
                    self.surfaces[row + column] += (covered / SUB_ROWS as f64) as f32;
                }
            }
        }
    }

    pub(super) fn settle_surfaces(&mut self) {
        for (inland, surface) in self.inland.iter_mut().zip(&mut self.surfaces) {
            *inland = inland.max(surface.min(1.0));
            *surface = 0.0;
        }
    }

    pub(super) fn stroke(
        &mut self,
        points: &[LongitudeLatitude],
        width_texels: f64,
        strength: f32,
    ) {
        let reach = width_texels / 2.0 + 0.5;
        let limit = WATER_TEXELS as f64;
        for pair in points.windows(2) {
            let (start, end) = (self.texel(pair[0]), self.texel(pair[1]));
            let (dx, dy) = (end.0 - start.0, end.1 - start.1);
            let length_squared = (dx * dx + dy * dy).max(1e-12);
            let span = |a: f64, b: f64| {
                let low = (a.min(b) - reach).clamp(0.0, limit) as usize;
                let high = (a.max(b) + reach).ceil().clamp(0.0, limit) as usize;
                low..high
            };
            let columns = span(start.0, end.0);
            for row in span(start.1, end.1) {
                for column in columns.clone() {
                    let (x, y) = (column as f64 + 0.5 - start.0, row as f64 + 0.5 - start.1);
                    let along = ((x * dx + y * dy) / length_squared).clamp(0.0, 1.0);
                    let distance = (x - along * dx).hypot(y - along * dy);
                    let covered = (reach - distance).clamp(0.0, 1.0) as f32 * strength;
                    let texel = &mut self.inland[row * WATER_TEXELS + column];
                    *texel = texel.max(covered);
                }
            }
        }
    }

    pub(super) fn uniform_image(&self, mask: Option<&WaterMask>) -> Option<WaterImage> {
        let sea = match mask {
            None => SEA_UNKNOWN,
            Some(mask) => {
                let first = *mask.classes().first()?;
                if mask.classes().iter().any(|class| *class != first) {
                    return None;
                }
                match first {
                    WaterClass::Ocean => SEA_OCEAN,
                    WaterClass::Unknown => SEA_ENCLOSED,
                    WaterClass::Land => SEA_LAND,
                    WaterClass::River | WaterClass::Lake => return None,
                }
            }
        };
        let is_dry = self.inland.iter().all(|value| *value <= 0.0);
        is_dry.then(|| WaterImage::uniform(0, sea))
    }

    pub(super) fn merge_mask(
        &mut self,
        mask: Option<&WaterMask>,
        mouths: Option<&Mouths>,
    ) -> Vec<u8> {
        let Some(mask) = mask else {
            return vec![SEA_UNKNOWN; WATER_TEXELS * WATER_TEXELS];
        };
        let mut sea = Vec::with_capacity(WATER_TEXELS * WATER_TEXELS);
        for (index, inland) in self.inland.iter_mut().enumerate() {
            let position =
                |texel: usize| (texel as f64 + 0.5) / WATER_TEXELS as f64 * TILE_CELLS as f64;
            let (column, row) = (
                position(index % WATER_TEXELS),
                position(index / WATER_TEXELS),
            );
            let (left, top) = (column as usize, row as usize);
            let (u, v) = (column - left as f64, row - top as f64);
            let (mut wet, mut salt) = (0.0, 0.0);
            for (right, down, weight) in [
                (0, 0, (1.0 - u) * (1.0 - v)),
                (1, 0, u * (1.0 - v)),
                (0, 1, (1.0 - u) * v),
                (1, 1, u * v),
            ] {
                let (inland_share, sea_value) = match mask.at(left + right, top + down) {
                    WaterClass::River | WaterClass::Lake => {
                        let salt =
                            mouths.map_or(0.0, |mouths| mouths.salt_at(left + right, top + down));
                        (1.0, (salt * f32::from(SEA_OCEAN)).round() as u8)
                    }
                    WaterClass::Ocean => {
                        let plume =
                            mouths.map_or(0.0, |mouths| mouths.plume_at(left + right, top + down));
                        (f64::from(plume), SEA_OCEAN)
                    }
                    WaterClass::Unknown => (0.0, SEA_ENCLOSED),
                    WaterClass::Land => (0.0, SEA_LAND),
                };
                wet += inland_share * weight;
                salt += f64::from(sea_value) * weight;
            }
            *inland = inland.max(wet as f32);
            sea.push(salt.round() as u8);
        }
        sea
    }
}
