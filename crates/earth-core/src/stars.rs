use std::path::Path;

use glam::{DMat3, DVec3};
use serde::Deserialize;

use crate::data_file::{DataError, inflate_exact, parse_metadata, read, read_optional};
use crate::solar::greenwich_sidereal_angle;
use crate::time::Instant;

const RECORD_BYTES: usize = 20;
const MOST_STARS: usize = 200_000;
const MILLIARCSECONDS_PER_DEGREE: f64 = 3_600_000.0;
const DAYS_PER_YEAR: f64 = 365.25;
const AVERAGE_COLOR_INDEX: f64 = 0.6;
const DARK_SKY_LIMIT: f64 = 6.5;
const FULL_MOON_LOSS: f64 = 2.5;
const LIMIT_BY_SUN_ALTITUDE: [(f64, f64); 6] = [
    (-18.0, DARK_SKY_LIMIT),
    (-12.0, 4.8),
    (-6.0, 1.5),
    (0.0, -2.5),
    (10.0, -5.0),
    (90.0, -6.0),
];

#[derive(Clone, Debug, Deserialize)]
pub struct StarMetadata {
    pub source: String,
    pub attribution: String,
    pub license: String,
    pub count: usize,
    pub file: String,
    pub encoding: String,
    pub missing_color: i16,
}

impl StarMetadata {
    fn problem(&self) -> Option<String> {
        if self.encoding != "zlib-star-i32x4-i16x2-le" {
            return Some(format!("codificação desconhecida: {}", self.encoding));
        }
        (self.count == 0 || self.count > MOST_STARS)
            .then(|| "quantidade de estrelas inválida".to_owned())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Star {
    direction: DVec3,
    motion_per_year: DVec3,
    pub magnitude: f64,
    pub color_index: Option<f64>,
}

impl Star {
    fn decode(record: &[u8; RECORD_BYTES], missing_color: i16) -> Self {
        let angle = |start: usize| {
            let bytes = std::array::from_fn(|index| record[start + index]);
            (f64::from(i32::from_le_bytes(bytes)) / MILLIARCSECONDS_PER_DEGREE).to_radians()
        };
        let small = |start: usize| i16::from_le_bytes([record[start], record[start + 1]]);
        let (sin_ra, cos_ra) = angle(0).sin_cos();
        let (sin_dec, cos_dec) = angle(4).sin_cos();
        let east = DVec3::new(-sin_ra, cos_ra, 0.0);
        let north = DVec3::new(-sin_dec * cos_ra, -sin_dec * sin_ra, cos_dec);
        let color = small(18);
        Self {
            direction: DVec3::new(cos_dec * cos_ra, cos_dec * sin_ra, sin_dec),
            motion_per_year: east * angle(8) + north * angle(12),
            magnitude: f64::from(small(16)) / 1000.0,
            color_index: (color != missing_color).then(|| f64::from(color) / 1000.0),
        }
    }

    pub fn direction_at(&self, instant: Instant) -> DVec3 {
        let years = instant.days_since_j2000() / DAYS_PER_YEAR;
        (self.direction + self.motion_per_year * years).normalize()
    }

    pub fn color(&self) -> [f64; 3] {
        let index = self
            .color_index
            .unwrap_or(AVERAGE_COLOR_INDEX)
            .clamp(-0.4, 2.0);
        black_body_color(temperature_k(index))
    }
}

pub struct StarCatalog {
    pub metadata: StarMetadata,
    pub stars: Vec<Star>,
}

impl StarCatalog {
    pub fn open(folder: &Path) -> Result<Option<Self>, DataError> {
        let path = folder.join("metadata.json");
        let Some(bytes) = read_optional(&path)? else {
            return Ok(None);
        };
        let metadata = parse_metadata(&path, &bytes, StarMetadata::problem)?;
        let path = folder.join(&metadata.file);
        let raw = inflate_exact(&read(&path)?, metadata.count * RECORD_BYTES)
            .map_err(|detail| DataError::InvalidContent { path, detail })?;
        let stars = raw
            .as_chunks()
            .0
            .iter()
            .map(|record| Star::decode(record, metadata.missing_color))
            .collect();
        Ok(Some(Self { metadata, stars }))
    }
}

pub fn j2000_to_earth_fixed(instant: Instant) -> DMat3 {
    let t = instant.centuries_since_j2000();
    let arcseconds = |linear: f64, square: f64, cube: f64| {
        ((linear + (square + cube * t) * t) * t / 3600.0).to_radians()
    };
    let zeta = arcseconds(2306.2181, 0.30188, 0.017998);
    let z = arcseconds(2306.2181, 1.09468, 0.018203);
    let theta = arcseconds(2004.3109, -0.42665, -0.041833);
    DMat3::from_rotation_z(z - greenwich_sidereal_angle(instant))
        * DMat3::from_rotation_y(-theta)
        * DMat3::from_rotation_z(zeta)
}

pub fn limiting_magnitude(
    sun_altitude_deg: f64,
    moon_altitude_deg: f64,
    moon_illuminated_fraction: f64,
) -> f64 {
    let altitude = sun_altitude_deg.clamp(-18.0, 90.0);
    let by_sun = LIMIT_BY_SUN_ALTITUDE
        .windows(2)
        .find(|pair| altitude <= pair[1].0)
        .map_or(DARK_SKY_LIMIT, |pair| {
            let [(low, start), (high, end)] = [pair[0], pair[1]];
            start + (end - start) * (altitude - low) / (high - low)
        });
    let moon_height = (moon_altitude_deg / 20.0).clamp(0.0, 1.0);
    let by_moon = DARK_SKY_LIMIT - FULL_MOON_LOSS * moon_illuminated_fraction.powi(3) * moon_height;
    by_sun.min(by_moon)
}

fn temperature_k(color_index: f64) -> f64 {
    let scaled = 0.92 * color_index;
    4600.0 * (1.0 / (scaled + 1.7) + 1.0 / (scaled + 0.62))
}

fn black_body_color(temperature_k: f64) -> [f64; 3] {
    let radiance =
        |wavelength_nm: f64, at: f64| 1.0 / (14_387_769.0 / (wavelength_nm * at)).exp_m1();
    let relative = [610.0, 550.0, 465.0]
        .map(|wavelength| radiance(wavelength, temperature_k) / radiance(wavelength, 6500.0));
    let brightest = relative.into_iter().fold(0.0, f64::max);
    relative.map(|value| value / brightest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};
    use crate::geodesy::Geodetic;
    use crate::solar::{Body, SolarSystem};
    use crate::time::CivilTime;

    type Record = ([i32; 4], [i16; 2]);

    const SIRIUS: Record = ([364_633_974, -60_178_018, -546, -1_223], [-1_440, 9]);
    const MINTAKA: Record = ([298_806_030, -1_076_731, 2, 1], [2_250, -175]);
    const ALNILAM: Record = ([302_592_186, -4_326_912, 1, -1], [1_690, -184]);
    const ALNITAK: Record = ([306_682_902, -6_993_259, 4, 3], [1_740, -199]);
    const ACRUX: Record = ([671_938_794, -227_156_731, -35, -15], [770, -243]);
    const GACRUX: Record = ([676_049_166, -205_607_563, 28, -264], [1_590, 1_600]);

    fn instant(year: i64, month: u32, day: u32, hour: u32) -> Instant {
        Instant::from_civil(CivilTime {
            year,
            month,
            day,
            hour,
            minute: 0,
        })
    }

    fn catalog() -> StarCatalog {
        StarCatalog::open(&real_data().join("stars"))
            .unwrap()
            .expect("data/stars is generated by pipelines/stars")
    }

    fn star((angles, colors): Record) -> Star {
        let bytes: Vec<u8> = angles
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .chain(colors.iter().flat_map(|value| value.to_le_bytes()))
            .collect();
        Star::decode(bytes[..].try_into().unwrap(), i16::MIN)
    }

    fn altitude_and_azimuth(star: &Star, when: Instant) -> (f64, f64) {
        let frame = Geodetic::new(-8.05, -34.9, 0.0).enu_frame();
        let direction = j2000_to_earth_fixed(when) * star.direction_at(when);
        let azimuth = direction
            .dot(frame.east)
            .atan2(direction.dot(frame.north))
            .to_degrees()
            .rem_euclid(360.0);
        (direction.dot(frame.up).asin().to_degrees(), azimuth)
    }

    #[test]
    fn stars_over_recife_match_astropy() {
        let christmas = instant(2026, 12, 25, 1);
        let autumn = instant(2026, 5, 15, 0);
        let future = instant(2045, 5, 15, 0);
        let published: [(Record, Instant, f64, f64); 10] = [
            (SIRIUS, christmas, 61.411, 110.417),
            (MINTAKA, christmas, 77.606, 51.639),
            (ALNILAM, christmas, 77.290, 57.852),
            (ALNITAK, christmas, 76.687, 63.251),
            (ACRUX, christmas, -2.965, 155.554),
            (ACRUX, autumn, 34.250, 185.863),
            (GACRUX, autumn, 40.211, 186.833),
            (SIRIUS, autumn, -3.617, 252.503),
            (ACRUX, future, 34.135, 185.899),
            (SIRIUS, future, -3.784, 252.446),
        ];
        for (record, when, altitude, azimuth) in published {
            let found = altitude_and_azimuth(&star(record), when);
            let azimuth_error = (found.1 - azimuth) * altitude.to_radians().cos();
            assert!((found.0 - altitude).abs() < 0.02, "{found:?} {altitude}");
            assert!(azimuth_error.abs() < 0.02, "{found:?} {azimuth}");
        }
    }

    #[test]
    fn stars_and_sun_share_the_same_frame() {
        let when = instant(2026, 3, 20, 15);
        let sun = SolarSystem::at(when, 0).position(Body::Sun).normalize();
        let equinox_of_date = j2000_to_earth_fixed(when) * DVec3::X;
        let precession = 50.29 / 3600.0 * 26.2;
        let separation = sun.angle_between(equinox_of_date).to_degrees();
        assert!((separation - precession).abs() < 0.03, "{separation}");
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_catalog_is_sorted_and_reaches_the_naked_eye_limit() {
        let stars = catalog().stars;
        for record in [SIRIUS, MINTAKA, ALNILAM, ALNITAK, ACRUX, GACRUX] {
            assert!(stars.contains(&star(record)));
        }
        assert!((8_000..9_500).contains(&stars.len()), "{}", stars.len());
        assert!(stars.is_sorted_by(|a, b| a.magnitude <= b.magnitude));
        assert!((stars[0].magnitude + 1.44).abs() < 0.03);
        assert!(stars.last().unwrap().magnitude <= 6.5);
    }

    #[test]
    fn stars_fade_with_daylight_twilight_and_moonlight() {
        assert_eq!(limiting_magnitude(-40.0, -10.0, 1.0), 6.5);
        assert_eq!(limiting_magnitude(-40.0, 60.0, 0.0), 6.5);
        assert_eq!(limiting_magnitude(-40.0, 60.0, 1.0), 4.0);
        assert!((limiting_magnitude(-6.0, -10.0, 0.0) - 1.5).abs() < 1e-9);
        assert!(limiting_magnitude(5.0, -10.0, 0.0) < -1.44);
        assert_eq!(limiting_magnitude(90.0, -10.0, 0.0), -6.0);
        let limits: Vec<f64> = (-20..90)
            .map(|altitude| limiting_magnitude(f64::from(altitude), -10.0, 0.0))
            .collect();
        assert!(limits.is_sorted_by(|a, b| a >= b));
    }

    #[test]
    fn hot_stars_are_blue_and_cool_stars_are_red() {
        let color = |index| black_body_color(temperature_k(index));
        let [red, _, blue] = color(-0.2);
        assert!(blue == 1.0 && red < 0.8);
        let [red, _, blue] = color(1.8);
        assert!(red == 1.0 && blue < 0.5);
        assert!((temperature_k(0.65) - 5770.0).abs() < 150.0);
    }

    #[test]
    fn missing_folder_is_not_an_error_and_damaged_file_is() {
        let folder = Folder::new();
        assert!(StarCatalog::open(&folder.0).unwrap().is_none());
        let metadata = r#"{"source":"s","attribution":"a","license":"l","count":2,"file":"stars.bin","encoding":"zlib-star-i32x4-i16x2-le","missing_color":-32768}"#;
        folder.write("metadata.json", metadata.as_bytes());
        folder.write("stars.bin", &deflate(&[0; RECORD_BYTES]));
        assert!(matches!(
            StarCatalog::open(&folder.0),
            Err(DataError::InvalidContent { .. })
        ));
    }
}
