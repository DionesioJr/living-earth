use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::data_file::{DataError, inflate_exact, parse_metadata, read};
use crate::geodesy::wrap_longitude;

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
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};

    const WIDTH: usize = 1440;
    const HEIGHT: usize = 721;
    const MISSING: i16 = -32768;
    const RECIFE: (f64, f64) = (-8.05, -34.9);
    const LONDON: (f64, f64) = (51.5, -0.12);
    const SOUTH_POLE: (f64, f64) = (-90.0, 0.0);

    struct SourceSample {
        field: WeatherField,
        recife: [i16; 4],
        london: [i16; 4],
        south_pole: [i16; 4],
    }

    fn source_samples() -> [SourceSample; FIELD_COUNT] {
        let sample = |field, recife, london, south_pole| SourceSample {
            field,
            recife,
            london,
            south_pole,
        };
        [
            sample(
                WeatherField::Temperature,
                [2697, 2787, 2657, 2777],
                [1287, 1277, 1207, 1187],
                [-1423, -1423, -1483, -1483],
            ),
            sample(
                WeatherField::WindEast,
                [-272, -418, -251, -427],
                [465, 478, 533, 622],
                [289, 290, 299, 301],
            ),
            sample(
                WeatherField::WindNorth,
                [176, 264, 158, 234],
                [183, 162, 169, 177],
                [-379, -378, -387, -386],
            ),
            sample(WeatherField::CloudCover, [0; 4], [10000; 4], [10000; 4]),
            sample(
                WeatherField::PrecipitationRate,
                [0; 4],
                [0; 4],
                [3, 3, 1, 1],
            ),
            sample(
                WeatherField::SnowDepth,
                [0, MISSING, 0, MISSING],
                [0; 4],
                [1006; 4],
            ),
            sample(
                WeatherField::SeaIceConcentration,
                [MISSING, 0, MISSING, 0],
                [MISSING; 4],
                [MISSING; 4],
            ),
            sample(WeatherField::LandIce, [0; 4], [0; 4], [1; 4]),
            sample(
                WeatherField::Pressure,
                [1290, 1273, 1290, 1276],
                [2176, 2168, 2236, 2226],
                [-1584, -1584, -1547, -1547],
            ),
            sample(
                WeatherField::RelativeHumidity,
                [6360, 6700, 6560, 6770],
                [8760, 8760, 9160, 9270],
                [9480, 9480, 9510, 9510],
            ),
        ]
    }

    fn unscaled_grid(width: usize, height: usize, stored: Vec<i16>) -> WeatherGrid {
        WeatherGrid {
            width,
            height,
            stored,
            missing_value: MISSING,
            scale: 1.0,
            offset: 0.0,
        }
    }

    fn scale_and_offset(field: WeatherField) -> (f64, f64) {
        match field {
            WeatherField::SnowDepth => (0.001, 0.0),
            WeatherField::LandIce => (1.0, 0.0),
            WeatherField::Pressure => (0.01, 1000.0),
            _ => (0.01, 0.0),
        }
    }

    fn fixture() -> Folder {
        let folder = Folder::new();
        let mut fields = Vec::new();
        for sample in source_samples() {
            let mut grid = vec![0i16; WIDTH * HEIGHT];
            for ((column, row), corners) in [
                ((580, 392), sample.recife),
                ((719, 154), sample.london),
                ((720, 719), sample.south_pole),
            ] {
                for (index, value) in corners.into_iter().enumerate() {
                    grid[(row + index / 2) * WIDTH + column + index % 2] = value;
                }
            }
            let raw: Vec<u8> = grid.iter().flat_map(|value| value.to_le_bytes()).collect();
            let key = sample.field.key();
            folder.write(&format!("v1/{key}.bin"), &deflate(&raw));
            let (scale, offset) = scale_and_offset(sample.field);
            let own = if sample.field == WeatherField::SeaIceConcentration {
                r#","source":"OSI SAF","attribution":"EUMETSAT","valid_time":"ontem""#
            } else {
                ""
            };
            fields.push(format!(
                r#""{key}":{{"file":"v1/{key}.bin","unit":"u","scale":{scale:?},"offset":{offset:?}{own}}}"#
            ));
        }
        folder.write(
            "metadata.json",
            format!(
                r#"{{"source":"GFS","attribution":"NOAA","valid_time":"hoje","width":{WIDTH},"height":{HEIGHT},"encoding":"zlib-i16le","missing_value":{MISSING},"fields":{{{}}}}}"#,
                fields.join(",")
            )
            .as_bytes(),
        );
        folder
    }

    fn assert_sample(weather: &Weather, field: WeatherField, place: (f64, f64), expected: f64) {
        let found = weather.sample(field, place.0, place.1).unwrap();
        assert!(
            (found - expected).abs() < 1e-3,
            "{field:?} em {place:?}: {found}, esperado {expected}"
        );
    }

    #[test]
    fn matches_the_python_interpolation_of_the_raw_source() {
        let folder = fixture();
        let weather = Weather::open(&folder.0).unwrap();
        for (field, recife, london, south_pole) in [
            (WeatherField::Temperature, 27.274, 12.818, -14.83),
            (WeatherField::WindEast, -3.286, 4.7176, 2.99),
            (WeatherField::WindNorth, 2.0664, 1.7208, -3.87),
            (WeatherField::CloudCover, 0.0, 100.0, 100.0),
            (WeatherField::PrecipitationRate, 0.0, 0.0, 0.01),
            (WeatherField::SnowDepth, 0.0, 0.0, 1.006),
            (WeatherField::LandIce, 0.0, 0.0, 1.0),
            (WeatherField::Pressure, 1012.8344, 1021.7184, 984.53),
            (WeatherField::RelativeHumidity, 65.256, 87.6, 95.1),
        ] {
            assert_sample(&weather, field, RECIFE, recife);
            assert_sample(&weather, field, LONDON, london);
            assert_sample(&weather, field, SOUTH_POLE, south_pole);
        }
    }

    #[test]
    fn missing_sea_ice_means_land() {
        let folder = fixture();
        let weather = Weather::open(&folder.0).unwrap();
        let ice =
            |place: (f64, f64)| weather.sample(WeatherField::SeaIceConcentration, place.0, place.1);
        assert_eq!(ice(RECIFE), None);
        assert_eq!(ice(LONDON), None);
        assert_eq!(ice(SOUTH_POLE), None);
        assert_eq!(ice((-8.05, -34.8)), Some(0.0));
    }

    #[test]
    fn snow_exists_only_on_land() {
        let folder = fixture();
        let weather = Weather::open(&folder.0).unwrap();
        let snow =
            |latitude, longitude| weather.sample(WeatherField::SnowDepth, latitude, longitude);
        assert_eq!(snow(-8.05, -34.95), Some(0.0));
        assert_eq!(snow(-8.05, -34.8), None);
        assert_eq!(snow(0.0, -25.0), None);
    }

    #[test]
    fn fields_may_have_their_own_origin() {
        let folder = fixture();
        let weather = Weather::open(&folder.0).unwrap();
        let ice = weather.metadata().origin(WeatherField::SeaIceConcentration);
        assert_eq!(
            (ice.source, ice.attribution, ice.valid_time),
            ("OSI SAF", "EUMETSAT", "ontem")
        );
        let snow = weather.metadata().origin(WeatherField::SnowDepth);
        assert_eq!(
            (snow.source, snow.attribution, snow.valid_time),
            ("GFS", "NOAA", "hoje")
        );
    }

    #[test]
    fn interpolation_wraps_at_the_antimeridian() {
        let grid = unscaled_grid(4, 3, (0..12).map(|index| index % 4).collect());
        assert_eq!(grid.sample(0.0, 90.0), Some(3.0));
        assert_eq!(grid.sample(0.0, 135.0), Some(1.5));
        assert_eq!(grid.sample(0.0, 180.0), Some(0.0));
        assert_eq!(grid.sample(0.0, -180.0), Some(0.0));
        assert_eq!(grid.sample(-90.0, 157.5), Some(0.75));
        assert_eq!(grid.sample(90.0, 495.0), Some(1.5));
    }

    #[test]
    fn missing_neighbors_never_dilute_the_value() {
        let row = [8, MISSING, MISSING, MISSING];
        let grid = unscaled_grid(4, 2, [row, row].concat());
        assert_eq!(grid.sample(0.0, -150.0), Some(8.0));
        assert_eq!(grid.sample(0.0, -120.0), None);
    }

    #[test]
    fn wind_direction_is_where_it_comes_from() {
        let from = |east_m_s, north_m_s| {
            Wind {
                east_m_s,
                north_m_s,
            }
            .blowing_from_deg()
        };
        assert_eq!(from(0.0, -5.0), 0.0);
        assert_eq!(from(-5.0, 0.0), 90.0);
        assert_eq!(from(0.0, 5.0), 180.0);
        assert_eq!(from(5.0, 0.0), 270.0);
        assert_eq!(from(0.0, 0.0), 0.0);
        let folder = fixture();
        let trade = Weather::open(&folder.0)
            .unwrap()
            .wind(RECIFE.0, RECIFE.1)
            .unwrap();
        assert!((trade.speed_m_s() - 3.8817).abs() < 1e-3);
        assert!((trade.blowing_from_deg() - 122.17).abs() < 0.01);
    }

    #[test]
    fn invalid_files_are_typed_errors() {
        let folder = fixture();
        folder.write("v1/pressure.bin", &deflate(&[0; 10]));
        assert!(matches!(
            Weather::open(&folder.0),
            Err(DataError::InvalidContent { .. })
        ));
        folder.write("metadata.json", b"{}");
        assert!(matches!(
            Weather::open(&folder.0),
            Err(DataError::InvalidMetadata { .. })
        ));
        assert!(matches!(
            Weather::open(&folder.0.join("nada")),
            Err(DataError::Read { .. })
        ));
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_weather_is_plausible() {
        let weather = Weather::open(&real_data().join("weather/current")).unwrap();
        for place in [RECIFE, LONDON, SOUTH_POLE] {
            for field in WeatherField::ALL {
                let value = weather.sample(field, place.0, place.1);
                println!("{} {place:?} {value:?}", field.key());
            }
        }
        let sample = |field, place: (f64, f64)| weather.sample(field, place.0, place.1);
        assert!((15.0..40.0).contains(&sample(WeatherField::Temperature, RECIFE).unwrap()));
        assert_eq!(sample(WeatherField::LandIce, SOUTH_POLE), Some(1.0));
        assert_eq!(sample(WeatherField::SeaIceConcentration, SOUTH_POLE), None);
        assert!(sample(WeatherField::SeaIceConcentration, (90.0, 0.0)).is_some());
        assert_eq!(sample(WeatherField::SnowDepth, (90.0, 0.0)), None);
    }
}
