use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use earth_core::geodesy::{Geodetic, SEMI_MINOR_AXIS_M};
use earth_core::terrain::HIGHEST_ELEVATION_M;
use earth_core::time::{CivilTime, Instant};
use earth_core::weather::{Weather, WeatherField, WeatherGrid};
use glam::{DVec3, Vec4};
use wgpu::util::DeviceExt;

use crate::format;
use crate::renderer::Gpu;

const LONGEST_DATA_DISTANCE_S: f64 = 3.0 * 86_400.0;
const FACE_SIDE: usize = 512;
const BARE_BELOW_M: f64 = 0.01;
const COVERED_ABOVE_M: f64 = 0.05;
const OPEN_WATER_BELOW: f64 = 0.10;
const ICE_ABOVE: f64 = 0.20;
const COAST_PASSES: usize = 4;
const BLOCK_DEG: f64 = 3.0;
const BLOCK_COLUMNS: usize = 120;
const BLOCK_ROWS: usize = 60;
const BLOCK_DIAGONAL_DEG: f64 = 4.5;

type Texel = [u8; 2];

struct SnowField {
    snow_depth: WeatherGrid,
    ice_concentration: WeatherGrid,
    snow_valid_at: Instant,
    ice_valid_at: Instant,
    snow_attribution: String,
    ice_attribution: String,
    fallback_attribution: String,
    faces: Vec<Texel>,
    degrees_to_nearest: Vec<f64>,
}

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

pub struct SnowTexture {
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    is_empty: bool,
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

fn parse_time(text: &str) -> Option<Instant> {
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

fn is_current(valid_at: Instant, now: Instant) -> bool {
    (valid_at.unix_seconds - now.unix_seconds).abs() <= LONGEST_DATA_DISTANCE_S
}

impl SnowField {
    fn is_in_sight(&self, eye: Geodetic, exaggeration: f64) -> bool {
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

    fn at(&self, place: Geodetic) -> (f64, f64) {
        let sample = |grid: &WeatherGrid| {
            grid.sample(place.latitude_deg, place.longitude_deg)
                .unwrap_or(0.0)
        };
        (sample(&self.snow_depth), sample(&self.ice_concentration))
    }

    fn open(folder: &Path) -> Result<Option<Self>, String> {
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

fn extended_past_the_coast(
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

fn degrees_to_nearest(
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

fn cube_direction(face: usize, column: usize, row: usize) -> DVec3 {
    let centered = |index: usize| (index as f64 + 0.5) / FACE_SIDE as f64 * 2.0 - 1.0;
    let (u, v) = (centered(column), centered(row));
    match face {
        0 => DVec3::new(1.0, -v, -u),
        1 => DVec3::new(-1.0, -v, u),
        2 => DVec3::new(u, 1.0, v),
        3 => DVec3::new(u, -1.0, -v),
        4 => DVec3::new(u, -v, 1.0),
        _ => DVec3::new(-u, -v, -1.0),
    }
}

fn sample((width, height): (usize, usize), values: &[f32], place: Geodetic) -> f32 {
    let x = (place.longitude_deg + 180.0) / 360.0 * width as f64;
    let y = (90.0 - place.latitude_deg) / 180.0 * (height - 1) as f64;
    let (left, top) = (x as usize, (y as usize).min(height - 2));
    let (u, v) = ((x - left as f64) as f32, (y - top as f64) as f32);
    let at = |right: usize, down: usize| values[(top + down) * width + (left + right) % width];
    (at(0, 0) * (1.0 - u) + at(1, 0) * u) * (1.0 - v) + (at(0, 1) * (1.0 - u) + at(1, 1) * u) * v
}

fn cube_faces(size: (usize, usize), on_land: &[f32], at_sea: &[f32]) -> Vec<Texel> {
    let to_byte = |value: f32| (value * 255.0).round() as u8;
    let mut faces = Vec::with_capacity(6 * FACE_SIDE * FACE_SIDE * 4 / 3);
    for face in 0..6 {
        let mut side = FACE_SIDE;
        let mut level: Vec<Texel> = (0..side * side)
            .map(|index| {
                let direction = cube_direction(face, index % side, index / side);
                let place = Geodetic::from_direction(direction);
                [on_land, at_sea].map(|values| to_byte(sample(size, values, place)))
            })
            .collect();
        loop {
            faces.extend_from_slice(&level);
            if side == 1 {
                break;
            }
            level = halved(&level, side);
            side /= 2;
        }
    }
    faces
}

fn halved(texels: &[Texel], side: usize) -> Vec<Texel> {
    let half = side / 2;
    (0..half * half)
        .map(|index| {
            let corner = index / half * 2 * side + index % half * 2;
            std::array::from_fn(|channel| {
                let sum: u16 = [corner, corner + 1, corner + side, corner + side + 1]
                    .into_iter()
                    .map(|texel| u16::from(texels[texel][channel]))
                    .sum();
                ((sum + 2) / 4) as u8
            })
        })
        .collect()
}

impl SnowTexture {
    pub fn empty(gpu: &Gpu) -> Self {
        Self::new(gpu, 1, &[[0; 2]; 6], true)
    }

    pub fn load(&mut self, gpu: &Gpu, frame: &SnowFrame) -> bool {
        let was_empty = self.is_empty;
        if was_empty {
            *self = Self::new(gpu, FACE_SIDE as u32, &frame.field.faces, false);
        }
        was_empty
    }

    fn new(gpu: &Gpu, side: u32, faces: &[Texel], is_empty: bool) -> Self {
        let texture = gpu.device.create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("snow"),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 6,
                },
                mip_level_count: side.ilog2() + 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: wgpu::TextureFormat::Rg8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(faces),
        );
        Self {
            view: texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::Cube),
                ..Default::default()
            }),
            sampler: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("snow"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            is_empty,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (usize, usize) = (1440, 721);

    fn face_and_texel(direction: DVec3) -> (usize, usize) {
        (0..6)
            .flat_map(|face| (0..FACE_SIDE * FACE_SIDE).map(move |texel| (face, texel)))
            .max_by(|a, b| {
                let along = |(face, texel): (usize, usize)| {
                    cube_direction(face, texel % FACE_SIDE, texel / FACE_SIDE)
                        .normalize()
                        .dot(direction)
                };
                along(*a).total_cmp(&along(*b))
            })
            .unwrap()
    }

    fn texel_at(faces: &[Texel], latitude: f64, longitude: f64) -> Texel {
        let (face, texel) = face_and_texel(Geodetic::new(latitude, longitude, 0.0).up());
        faces[face * (faces.len() / 6) + texel]
    }

    #[test]
    fn the_coast_takes_the_value_of_the_nearest_known_cells() {
        let values = extended_past_the_coast(SIZE, |column, row| {
            (column < 720).then_some(if row < 360 { 1.0 } else { 0.0 })
        });
        assert_eq!(values[100 * 1440 + 722], 1.0);
        assert_eq!(values[600 * 1440 + 722], 0.0);
        assert_eq!(values[300 * 1440 + 900], 0.0);
    }

    #[test]
    fn every_place_reads_its_own_cell_of_the_cube() {
        let on_land: Vec<f32> = (0..SIZE.0 * SIZE.1)
            .map(|index| (index / SIZE.0) as f32 / 720.0)
            .collect();
        let at_sea: Vec<f32> = (0..SIZE.0 * SIZE.1)
            .map(|index| {
                ((index % SIZE.0) as f32 / 1440.0 * std::f32::consts::TAU).cos() / 2.0 + 0.5
            })
            .collect();
        let faces = cube_faces(SIZE, &on_land, &at_sea);
        assert_eq!(faces.len(), 6 * (FACE_SIDE * FACE_SIDE * 4 - 1) / 3);
        for (latitude, longitude) in [
            (-8.05, -34.9),
            (71.0, -40.0),
            (46.0, 8.0),
            (-89.0, 12.0),
            (0.0, 179.9),
        ] {
            let [land, sea] = texel_at(&faces, latitude, longitude);
            let row = (90.0 - latitude) / 180.0 * 255.0;
            let wave = (((longitude + 180.0_f64).to_radians()).cos() / 2.0 + 0.5) * 255.0;
            assert!(
                (f64::from(land) - row).abs() < 1.0,
                "{latitude} {land} {row}"
            );
            assert!(
                (f64::from(sea) - wave).abs() < 2.5 || latitude < -88.0,
                "{longitude} {sea} {wave}"
            );
        }
    }

    #[test]
    fn distance_to_the_nearest_ice_never_overestimates() {
        let ice = (200 * SIZE.0) + 300;
        let empty = vec![0.0; SIZE.0 * SIZE.1];
        let mut at_sea = empty.clone();
        at_sea[ice] = 0.5;
        let nearest = degrees_to_nearest(SIZE, &empty, &at_sea);
        let place = Geodetic::new(90.0 - 200.0 / 4.0, 300.0 / 4.0 - 180.0, 0.0).up();
        for (latitude, longitude) in [(40.0, -105.0), (0.0, 0.0), (-89.0, 50.0), (38.0, 179.9)] {
            let eye = Geodetic::new(latitude, longitude, 0.0);
            let exact = eye.up().dot(place).clamp(-1.0, 1.0).acos().to_degrees();
            let column = ((longitude + 180.0) / BLOCK_DEG) as usize;
            let row = ((90.0 - latitude) / BLOCK_DEG) as usize;
            let found = nearest[row * BLOCK_COLUMNS + column] - BLOCK_DIAGONAL_DEG;
            assert!(found <= exact && found > exact - 9.0, "{found} {exact}");
        }
    }

    #[test]
    fn data_older_than_three_days_is_not_current() {
        let valid = parse_time("2026-12-24T12:00:00Z").unwrap();
        assert!(is_current(valid, valid.plus_seconds(3.0 * 86_400.0)));
        assert!(!is_current(
            valid,
            valid.plus_seconds(3.0 * 86_400.0 + 60.0)
        ));
        assert!(!is_current(valid, valid.plus_seconds(-4.0 * 86_400.0)));
        assert_eq!(parse_time("ontem"), None);
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_snow_covers_the_cold_places_only() {
        let data = std::env::var_os("EARTH_DATA").map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
            Into::into,
        );
        let field = SnowField::open(&data.join("weather/current"))
            .unwrap()
            .unwrap();
        let at = |latitude, longitude| texel_at(&field.faces, latitude, longitude);
        assert_eq!(at(-8.05, -34.9), [0, 0]);
        assert_eq!(at(-3.85, -32.42), [0, 0]);
        assert!(at(72.0, -40.0)[0] > 250);
        assert!(at(-85.0, 0.0)[0] > 250);
        assert!(at(88.0, 0.0)[1] > 200);
        let sees = |latitude, longitude, height| {
            field.is_in_sight(Geodetic::new(latitude, longitude, height), 1.0)
        };
        assert!(!sees(-8.05, -34.9, 2_500.0));
        assert!(!sees(-3.85, -32.42, 5_000.0));
        assert!(sees(46.0, 8.0, 100.0));
        assert!(sees(45.0, 12.0, 10_000.0));
        assert!(sees(-8.05, -34.9, 2.0e7));
        assert!(field.ice_attribution.contains("OSI SAF"));
        assert!(field.fallback_attribution.contains("GFS"));
    }
}
