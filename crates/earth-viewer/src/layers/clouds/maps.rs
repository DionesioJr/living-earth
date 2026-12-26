use earth_core::weather::clouds::{CloudField, CloudForecast, Column, column};

use super::ground::sample_ground;
use super::noise::to_byte;

pub const COVER_SIZE: (usize, usize) = (1440, 721);
pub const WIND_SIZE: (usize, usize) = (360, 181);
const HIGHEST_GROUND_M: f64 = 8_000.0;
const WORKERS: usize = 4;

pub struct StepMaps {
    pub step: usize,
    pub cover: Vec<[u8; 4]>,
    pub shape: Vec<[u8; 4]>,
    pub form: Vec<[u8; 4]>,
    pub wind: Vec<[u8; 4]>,
    pub upper_wind: Vec<[u8; 4]>,
}

pub fn position((width, height): (usize, usize), index: usize) -> (f64, f64) {
    let (column, row) = (index % width, index / width);
    (
        90.0 - row as f64 * 180.0 / (height - 1) as f64,
        column as f64 * 360.0 / width as f64 - 180.0,
    )
}

pub fn texel(sky: &Column) -> [[u8; 4]; 3] {
    let level = |metres: f64, unit: f64| (metres / unit).round().clamp(0.0, 255.0) as u8;
    let (low, middle, high) = (sky.low, sky.middle, sky.high);
    [
        [
            to_byte(low.cover),
            to_byte(middle.cover),
            to_byte(high.cover),
            to_byte(low.form),
        ],
        [
            level(low.base_m, 16.0),
            level(low.top_m - low.base_m, 64.0),
            level(middle.base_m, 32.0),
            level(middle.top_m - middle.base_m, 16.0),
        ],
        [
            level(high.base_m, 64.0),
            to_byte(sky.darkness),
            to_byte(middle.form),
            to_byte(high.form),
        ],
    ]
}

fn wind_byte(speed: Option<f64>) -> u8 {
    (speed.unwrap_or(0.0) + 128.0).round().clamp(0.0, 255.0) as u8
}

impl StepMaps {
    pub fn build(forecast: &CloudForecast, ground: &[f64], step: usize) -> Self {
        let (width, height) = COVER_SIZE;
        let mut texels = vec![[[0; 4]; 3]; width * height];
        let chunk = width * height.div_ceil(WORKERS);
        std::thread::scope(|scope| {
            for (part, slice) in texels.chunks_mut(chunk).enumerate() {
                scope.spawn(move || {
                    for (offset, value) in slice.iter_mut().enumerate() {
                        let (latitude, longitude) = position(COVER_SIZE, part * chunk + offset);
                        *value = texel(&column(&forecast.sounding(step, latitude, longitude)));
                    }
                });
            }
        });
        let winds = |fields: [CloudField; 2], index: usize| {
            let (latitude, longitude) = position(WIND_SIZE, index);
            fields.map(|field| wind_byte(forecast.sample_step(field, step, latitude, longitude)))
        };
        let cells = 0..WIND_SIZE.0 * WIND_SIZE.1;
        let wind = cells
            .clone()
            .map(|index| {
                let [a, b] = winds([CloudField::WindEast850, CloudField::WindNorth850], index);
                let [c, d] = winds([CloudField::WindEast500, CloudField::WindNorth500], index);
                [a, b, c, d]
            })
            .collect();
        let upper_wind = cells
            .map(|index| {
                let [a, b] = winds([CloudField::WindEast250, CloudField::WindNorth250], index);
                let (latitude, longitude) = position(WIND_SIZE, index);
                let lift = sample_ground(ground, latitude, longitude);
                [a, b, to_byte(lift / HIGHEST_GROUND_M), 0]
            })
            .collect();
        Self {
            step,
            cover: texels.iter().map(|t| t[0]).collect(),
            shape: texels.iter().map(|t| t[1]).collect(),
            form: texels.iter().map(|t| t[2]).collect(),
            wind,
            upper_wind,
        }
    }

    pub fn ground_m(&self, latitude: f64, longitude: f64) -> f64 {
        let (width, height) = WIND_SIZE;
        let column = ((longitude + 180.0) / 360.0 * width as f64).round() as usize % width;
        let row = ((90.0 - latitude) / 180.0 * (height - 1) as f64).round() as usize;
        let texel = self.upper_wind[row.min(height - 1) * width + column];
        f64::from(texel[2]) / 255.0 * HIGHEST_GROUND_M
    }

    pub fn bounds(
        &self,
        latitude: f64,
        longitude: f64,
        reach_deg: f64,
        exaggeration: f64,
    ) -> [[f64; 2]; 2] {
        let (width, height) = COVER_SIZE;
        let per_degree = 4.0;
        let row = ((90.0 - latitude) * per_degree).round() as isize;
        let column = ((longitude + 180.0) * per_degree).round() as isize;
        let rows = (reach_deg * per_degree) as isize;
        let widest = latitude.to_radians().cos().max(0.05);
        let columns = ((rows as f64 / widest) as isize).min(width as isize / 2);
        let stride = (rows / 40).max(1) as usize;
        let mut found = [[f64::MAX, f64::MIN]; 2];
        for down in (-rows..=rows).step_by(stride) {
            let row = (row + down).clamp(0, height as isize - 1) as usize;
            for right in (-columns..=columns).step_by(stride) {
                let at = (column + right).rem_euclid(width as isize) as usize;
                let index = row * width + at;
                let (cover, shape) = (self.cover[index], self.shape[index]);
                let layers = [
                    (cover[0], shape[0], 16.0, shape[1], 64.0),
                    (cover[1], shape[2], 32.0, shape[3], 16.0),
                ];
                for (slot, (amount, base, base_unit, depth, depth_unit)) in
                    found.iter_mut().zip(layers)
                {
                    if amount < 5 {
                        continue;
                    }
                    let (latitude, longitude) = position(COVER_SIZE, index);
                    let ground = self.ground_m(latitude, longitude);
                    let bottom = (f64::from(base) * base_unit).max(ground + 250.0)
                        + ground * (exaggeration - 1.0);
                    slot[0] = slot[0].min(bottom);
                    slot[1] = slot[1].max(bottom + f64::from(depth) * depth_unit);
                }
            }
        }
        found.map(|slot| if slot[1] > slot[0] { slot } else { [0.0, 0.0] })
    }
}
