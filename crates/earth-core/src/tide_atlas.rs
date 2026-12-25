use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Deserialize;

use crate::data_file::{DataError, inflate_exact, parse_metadata, read_optional};
use crate::geodesy::wrap_longitude;
use crate::tide::{EquilibriumTide, TideModel};
use crate::time::Instant;

const CONSTITUENT_COUNT: usize = 15;
const INFERRED_COUNT: usize = 4;
const CACHED_TILES: usize = 8;
const SECONDS_PER_DAY: f64 = 86_400.0;

const CONSTITUENTS: [&str; CONSTITUENT_COUNT] = [
    "2N2", "J1", "K1", "K2", "M2", "M4", "MF", "MM", "N2", "O1", "P1", "Q1", "S2", "SSA", "T2",
];
const K2: usize = 3;
const M2: usize = 4;
const N2: usize = 8;
const INFERRED_WEIGHTS: [[f64; 3]; INFERRED_COUNT] = [
    [0.069_439_968_323, 0.351_535_557_706, -0.046_278_307_672],
    [-0.006_104_695_053, 0.156_878_802_427, 0.006_755_704_028],
    [0.016_503_557_465, -0.013_307_812_292, 0.007_753_383_202],
    [0.077_137_765_667, -0.051_653_455_134, 0.027_869_916_824],
];

#[derive(Clone, Debug, Deserialize)]
pub struct TideMetadata {
    pub source: String,
    pub attribution: String,
    pub license: String,
    pub data_timestamp: String,
    pub constituents: Vec<String>,
    pub scale_m: f64,
    pub cells_per_degree: usize,
    pub tile_cells: usize,
    pub encoding: String,
    pub absent_distance: u8,
}

impl TideMetadata {
    fn problem(&self) -> Option<String> {
        if self.constituents != CONSTITUENTS {
            Some("constantes de maré diferentes das esperadas".to_owned())
        } else if self.encoding != "zlib(u8 distance_km, delta-i16le components)" {
            Some(format!("codificação desconhecida: {}", self.encoding))
        } else if self.scale_m <= 0.0 {
            Some("escala inválida".to_owned())
        } else if self.tile_cells == 0
            || self.tile_cells > 1024
            || self.cells_per_degree == 0
            || self.cells_per_degree > 64
            || !(180 * self.cells_per_degree).is_multiple_of(self.tile_cells)
        {
            Some("dimensões da grade inválidas".to_owned())
        } else {
            None
        }
    }

    fn samples(&self) -> usize {
        self.tile_cells + 1
    }
}

#[derive(Clone, Debug, PartialEq)]
struct TideTile {
    distance: Vec<u8>,
    components: Vec<i16>,
}

impl TideTile {
    fn decode(compressed: &[u8], metadata: &TideMetadata) -> Result<Self, String> {
        let count = metadata.samples() * metadata.samples();
        let mut distance = inflate_exact(compressed, count * (1 + 4 * CONSTITUENT_COUNT))?;
        let differences = distance.split_off(count);
        let mut components = Vec::with_capacity(count * 2 * CONSTITUENT_COUNT);
        for plane in differences.chunks_exact(count * 2) {
            let mut value = 0_i16;
            components.extend(plane.as_chunks().0.iter().map(|pair| {
                value = value.wrapping_add(i16::from_le_bytes(*pair));
                value
            }));
        }
        Ok(Self {
            distance,
            components,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TidalPlace {
    pub model_distance_km: f64,
    in_phase_m: [f64; CONSTITUENT_COUNT],
    quadrature_m: [f64; CONSTITUENT_COUNT],
}

impl TidalPlace {
    pub fn height_m(&self, forcing: &TidalForcing) -> f64 {
        (0..CONSTITUENT_COUNT)
            .map(|index| {
                self.in_phase_m[index] * forcing.cosine[index]
                    + self.quadrature_m[index] * forcing.sine[index]
            })
            .sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TidalForcing {
    cosine: [f64; CONSTITUENT_COUNT],
    sine: [f64; CONSTITUENT_COUNT],
}

impl TidalForcing {
    pub fn at(instant: Instant) -> Self {
        let longitudes = MeanLongitudes::at(instant);
        let nodal = NodalCorrections::at(&longitudes);
        let mut cosine = [0.0; CONSTITUENT_COUNT];
        let mut sine = [0.0; CONSTITUENT_COUNT];
        let terms = major_terms(&longitudes, &nodal);
        for (index, term) in terms.into_iter().enumerate() {
            (sine[index], cosine[index]) = term.components();
        }
        let inferred = inferred_terms(&longitudes, &nodal);
        for (term, weights) in inferred.into_iter().zip(INFERRED_WEIGHTS) {
            let (sin, cos) = term.components();
            for (index, weight) in [K2, N2, M2].into_iter().zip(weights) {
                cosine[index] += weight * cos;
                sine[index] += weight * sin;
            }
        }
        Self { cosine, sine }
    }
}

struct Term {
    factor: f64,
    angle: f64,
}

impl Term {
    fn new(argument_deg: f64, (factor, phase): (f64, f64)) -> Self {
        Self {
            factor,
            angle: argument_deg.to_radians() + phase,
        }
    }

    fn components(&self) -> (f64, f64) {
        let (sin, cos) = self.angle.sin_cos();
        (self.factor * sin, self.factor * cos)
    }
}

struct MeanLongitudes {
    solar_time: f64,
    moon: f64,
    sun: f64,
    lunar_perigee: f64,
    lunar_node: f64,
    solar_perigee: f64,
}

impl MeanLongitudes {
    fn at(instant: Instant) -> Self {
        let t = instant.centuries_since_j2000();
        let wrapped = |start: f64, rate: f64, square: f64| {
            ((square * t + rate) * t + start).rem_euclid(360.0)
        };
        Self {
            solar_time: instant.unix_seconds.rem_euclid(SECONDS_PER_DAY) / SECONDS_PER_DAY * 360.0,
            moon: wrapped(218.316_447_7, 481_267.881_234_21, -0.001_578_6),
            sun: wrapped(280.466_255_6, 36_000.769_830_81, 0.000_303_3),
            lunar_perigee: wrapped(83.353_246_5, 4_069.013_728_7, -0.010_32),
            lunar_node: wrapped(125.044_52, -1_934.136_261, 0.002_070_8),
            solar_perigee: wrapped(282.94, 1.719_2, 0.0),
        }
    }
}

struct NodalCorrections {
    lunar_semidiurnal: (f64, f64),
    lunar_diurnal: (f64, f64),
    lunisolar_semidiurnal: (f64, f64),
    lunisolar_diurnal: (f64, f64),
    elliptic_diurnal: (f64, f64),
    smaller_elliptic: (f64, f64),
    fortnightly: (f64, f64),
    monthly: (f64, f64),
}

impl NodalCorrections {
    fn at(longitudes: &MeanLongitudes) -> Self {
        let node = longitudes.lunar_node.to_radians();
        let inclination = (0.913_694_997 - 0.035_692_561 * node.cos()).acos();
        let half_node = (node / 2.0).tan();
        let first = (1.018_83 * half_node).atan();
        let second = (0.644_12 * half_node).atan();
        let (sin, cos) = (node - first - second).sin_cos();
        let xi = sin.atan2(cos);
        let nu = first - second;

        let sin_i = inclination.sin();
        let sin_2i = (2.0 * inclination).sin();
        let cos_half = (inclination / 2.0).cos();
        let tan_half_squared = (inclination / 2.0).tan().powi(2);
        let (sin_nu, cos_nu) = nu.sin_cos();
        let (sin_2nu, cos_2nu) = (2.0 * nu).sin_cos();
        let (sin_2p, cos_2p) = (2.0 * (longitudes.lunar_perigee.to_radians() - xi)).sin_cos();

        let lunar = (cos_half.powi(4) / 0.9154, 2.0 * (xi - nu));
        let ellipse = 1.0 - 12.0 * tan_half_squared * cos_2p + 36.0 * tan_half_squared.powi(2);
        Self {
            lunar_semidiurnal: lunar,
            lunar_diurnal: (sin_i * cos_half * cos_half / 0.38, 2.0 * xi - nu),
            lunisolar_semidiurnal: (
                (19.0444 * sin_i.powi(4) + 2.7702 * sin_i * sin_i * cos_2nu + 0.0981).sqrt(),
                -(sin_i * sin_i * sin_2nu).atan2(sin_i * sin_i * cos_2nu + 0.0727),
            ),
            lunisolar_diurnal: (
                (0.8965 * sin_2i * sin_2i + 0.6001 * sin_2i * cos_nu + 0.1006).sqrt(),
                -(sin_2i * sin_nu).atan2(sin_2i * cos_nu + 0.3347),
            ),
            elliptic_diurnal: (sin_2i / 0.7214, -nu),
            smaller_elliptic: (
                lunar.0 * ellipse.sqrt(),
                lunar.1 - sin_2p.atan2(1.0 / (6.0 * tan_half_squared) - cos_2p),
            ),
            fortnightly: (sin_i * sin_i / 0.1578, -2.0 * xi),
            monthly: ((2.0 / 3.0 - sin_i * sin_i) / 0.5021, 0.0),
        }
    }
}

fn major_terms(l: &MeanLongitudes, nodal: &NodalCorrections) -> [Term; CONSTITUENT_COUNT] {
    const STEADY: (f64, f64) = (1.0, 0.0);
    let (t, s, h, p, p1) = (
        l.solar_time,
        l.moon,
        l.sun,
        l.lunar_perigee,
        l.solar_perigee,
    );
    let lunar = nodal.lunar_semidiurnal;
    [
        Term::new(2.0 * t - 4.0 * s + 2.0 * h + 2.0 * p, lunar),
        Term::new(t + s + h - p + 90.0, nodal.elliptic_diurnal),
        Term::new(t + h + 90.0, nodal.lunisolar_diurnal),
        Term::new(2.0 * t + 2.0 * h, nodal.lunisolar_semidiurnal),
        Term::new(2.0 * t - 2.0 * s + 2.0 * h, lunar),
        Term::new(
            4.0 * t - 4.0 * s + 4.0 * h,
            (lunar.0 * lunar.0, 2.0 * lunar.1),
        ),
        Term::new(2.0 * s, nodal.fortnightly),
        Term::new(s - p, nodal.monthly),
        Term::new(2.0 * t - 3.0 * s + 2.0 * h + p, lunar),
        Term::new(t - 2.0 * s + h - 90.0, nodal.lunar_diurnal),
        Term::new(t - h - 90.0, STEADY),
        Term::new(t - 3.0 * s + h + p - 90.0, nodal.lunar_diurnal),
        Term::new(2.0 * t, STEADY),
        Term::new(2.0 * h, STEADY),
        Term::new(2.0 * t - h + p1, STEADY),
    ]
}

fn inferred_terms(l: &MeanLongitudes, nodal: &NodalCorrections) -> [Term; INFERRED_COUNT] {
    let (t, s, h, p) = (l.solar_time, l.moon, l.sun, l.lunar_perigee);
    let lunar = nodal.lunar_semidiurnal;
    [
        Term::new(2.0 * t - 4.0 * s + 4.0 * h, lunar),
        Term::new(2.0 * t - 3.0 * s + 4.0 * h - p, lunar),
        Term::new(2.0 * t - s + p + 180.0, lunar),
        Term::new(2.0 * t - s + 2.0 * h - p + 180.0, nodal.smaller_elliptic),
    ]
}

type CachedTile = ((usize, usize), Option<Arc<TideTile>>);

pub struct TideAtlas {
    folder: PathBuf,
    metadata: TideMetadata,
    cache: Mutex<VecDeque<CachedTile>>,
}

impl TideAtlas {
    pub fn open(folder: &Path) -> Result<Option<Self>, DataError> {
        let path = folder.join("metadata.json");
        let Some(bytes) = read_optional(&path)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            folder: folder.to_path_buf(),
            metadata: parse_metadata(&path, &bytes, TideMetadata::problem)?,
            cache: Mutex::default(),
        }))
    }

    pub fn metadata(&self) -> &TideMetadata {
        &self.metadata
    }

    pub fn place(&self, latitude_deg: f64, longitude_deg: f64) -> Option<TidalPlace> {
        let cells = self.metadata.tile_cells;
        let per_degree = self.metadata.cells_per_degree as f64;
        let row = (90.0 - latitude_deg.clamp(-90.0, 90.0)) * per_degree;
        let column = (wrap_longitude(longitude_deg) + 180.0) * per_degree;
        let last = |degrees: usize| degrees * self.metadata.cells_per_degree - 1;
        let top = (row as usize).min(last(180));
        let left = (column as usize).min(last(360));
        let tile = self.tile(left / cells, top / cells)?;
        self.interpolate(
            &tile,
            (left % cells, top % cells),
            (column - left as f64, row - top as f64),
        )
    }

    fn interpolate(
        &self,
        tile: &TideTile,
        (left, top): (usize, usize),
        (x, y): (f64, f64),
    ) -> Option<TidalPlace> {
        let samples = self.metadata.samples();
        let first = top * samples + left;
        let corners = [
            (first, (1.0 - x) * (1.0 - y)),
            (first + 1, x * (1.0 - y)),
            (first + samples, (1.0 - x) * y),
            (first + samples + 1, x * y),
        ]
        .map(|(cell, weight)| {
            let known = tile.distance[cell] != self.metadata.absent_distance;
            (cell, if known { weight } else { 0.0 })
        });
        let total: f64 = corners.iter().map(|(_, weight)| weight).sum();
        if total <= 0.0 {
            return None;
        }
        let blend = |value: &dyn Fn(usize) -> f64| {
            corners
                .iter()
                .filter(|(_, weight)| *weight > 0.0)
                .map(|(cell, weight)| weight * value(*cell))
                .sum::<f64>()
                / total
        };
        let plane = |index: usize| {
            let start = index * samples * samples;
            blend(&|cell| f64::from(tile.components[start + cell])) * self.metadata.scale_m
        };
        Some(TidalPlace {
            model_distance_km: blend(&|cell| f64::from(tile.distance[cell])),
            in_phase_m: std::array::from_fn(|index| plane(2 * index)),
            quadrature_m: std::array::from_fn(|index| plane(2 * index + 1)),
        })
    }

    fn tile(&self, column: usize, row: usize) -> Option<Arc<TideTile>> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, tile)) = cache.iter().find(|(key, _)| *key == (column, row)) {
            return tile.clone();
        }
        let tile = self.load(column, row).unwrap_or_else(|error| {
            eprintln!("{error}");
            None
        });
        if cache.len() == CACHED_TILES {
            cache.pop_front();
        }
        cache.push_back(((column, row), tile.clone()));
        tile
    }

    fn load(&self, column: usize, row: usize) -> Result<Option<Arc<TideTile>>, DataError> {
        let path = self.folder.join(format!("{column}/{row}.bin"));
        let Some(compressed) = read_optional(&path)? else {
            return Ok(None);
        };
        match TideTile::decode(&compressed, &self.metadata) {
            Ok(tile) => Ok(Some(Arc::new(tile))),
            Err(detail) => Err(DataError::InvalidContent { path, detail }),
        }
    }
}

impl TideModel for TideAtlas {
    fn height_m(&self, latitude_deg: f64, longitude_deg: f64, instant: Instant) -> f64 {
        self.place(latitude_deg, longitude_deg).map_or_else(
            || EquilibriumTide.height_m(latitude_deg, longitude_deg, instant),
            |place| place.height_m(&TidalForcing::at(instant)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};
    use crate::time::CivilTime;

    const CELLS: usize = 4;
    const SAMPLES: usize = CELLS + 1;
    const COUNT: usize = SAMPLES * SAMPLES;

    type Reference = [(f64, f64); CONSTITUENT_COUNT + INFERRED_COUNT];

    fn instant(year: i64, month: u32, day: u32, hour: u32, minute: u32) -> Instant {
        Instant::from_civil(CivilTime {
            year,
            month,
            day,
            hour,
            minute,
        })
    }

    fn metadata(constituents: &[&str]) -> Vec<u8> {
        format!(
            r#"{{"source":"EOT20","attribution":"a","license":"CC BY 4.0",
            "data_timestamp":"2021-06-25T00:00:00Z","constituents":{constituents:?},
            "scale_m":0.001,"cells_per_degree":1,"tile_cells":{CELLS},
            "encoding":"zlib(u8 distance_km, delta-i16le components)","absent_distance":255}}"#
        )
        .into_bytes()
    }

    fn tile(distance: [u8; COUNT], component: impl Fn(usize, usize) -> i16) -> Vec<u8> {
        let mut raw = distance.to_vec();
        for plane in 0..2 * CONSTITUENT_COUNT {
            let mut previous = 0_i16;
            for cell in 0..COUNT {
                let value = component(plane, cell);
                raw.extend(value.wrapping_sub(previous).to_le_bytes());
                previous = value;
            }
        }
        deflate(&raw)
    }

    fn published_atlas() -> TideAtlas {
        TideAtlas::open(&real_data().join("tides"))
            .unwrap()
            .expect("data/tides ausente")
    }

    #[test]
    fn astronomy_matches_the_schureman_reference_of_pytmd() {
        let references: [(Instant, Reference); 2] = [
            (
                instant(1959, 3, 14, 6, 20),
                [
                    (0.3636, 0.9708),
                    (0.832, 0.0641),
                    (-0.8862, 0.0203),
                    (-0.7524, 0.0409),
                    (0.2147, 1.0142),
                    (-0.9825, 0.4355),
                    (-0.1347, 0.624),
                    (-1.124, -0.0843),
                    (-0.29, -0.9953),
                    (-0.1701, -0.7957),
                    (0.9708, 0.2397),
                    (0.2291, 0.7807),
                    (-0.9848, -0.1736),
                    (0.9525, -0.3047),
                    (-0.5166, 0.8562),
                    (0.8551, -0.5861),
                    (-0.8965, 0.5205),
                    (-1.0305, -0.1125),
                    (0.3029, 1.0157),
                ],
            ),
            (
                instant(2003, 11, 30, 23, 40),
                [
                    (0.9749, -0.0464),
                    (0.6114, 0.9425),
                    (0.9209, -0.5677),
                    (-0.5325, 1.0861),
                    (-0.976, 0.0059),
                    (0.9525, -0.0115),
                    (0.4921, -1.2168),
                    (-0.019, 0.9151),
                    (0.0261, 0.9757),
                    (-0.9405, -0.63),
                    (0.9633, 0.2683),
                    (-0.6104, 0.9534),
                    (0.9848, -0.1736),
                    (-0.7532, 0.6578),
                    (0.9166, 0.3999),
                    (0.9583, 0.1853),
                    (-0.2051, 0.9542),
                    (0.2166, 0.9517),
                    (0.3035, 1.0947),
                ],
            ),
        ];
        for (when, reference) in references {
            let longitudes = MeanLongitudes::at(when);
            let nodal = NodalCorrections::at(&longitudes);
            let terms = major_terms(&longitudes, &nodal)
                .into_iter()
                .chain(inferred_terms(&longitudes, &nodal));
            for (index, (term, (cos, sin))) in terms.zip(reference).enumerate() {
                let (own_sin, own_cos) = term.components();
                assert!(
                    (own_cos - cos).abs() < 0.001 && (own_sin - sin).abs() < 0.001,
                    "{index}: {own_cos} {own_sin}, {cos} {sin}"
                );
            }
        }
    }

    #[test]
    fn inferred_waves_follow_the_neighbouring_major_waves() {
        let when = instant(2026, 12, 24, 12, 0);
        let longitudes = MeanLongitudes::at(when);
        let nodal = NodalCorrections::at(&longitudes);
        let own = &major_terms(&longitudes, &nodal)[M2].components();
        let added: f64 = inferred_terms(&longitudes, &nodal)
            .iter()
            .zip(INFERRED_WEIGHTS)
            .map(|(term, weights)| weights[2] * term.components().1)
            .sum();
        let forcing = TidalForcing::at(when);
        assert!((forcing.cosine[M2] - own.1 - added).abs() < 1e-12);
        assert!(added != 0.0);
    }

    #[test]
    fn interpolates_components_and_ignores_cells_without_tide() {
        let folder = Folder::new();
        folder.write("metadata.json", &metadata(&CONSTITUENTS));
        let mut distance = [0; COUNT];
        distance[1] = 255;
        distance[SAMPLES + 1] = 40;
        for cell in [3, 4, SAMPLES + 3, SAMPLES + 4] {
            distance[cell] = 255;
        }
        let component = |plane: usize, cell: usize| match plane {
            8 => 1000 * (cell / SAMPLES) as i16 + 100 * (cell % SAMPLES) as i16,
            9 => -30_000,
            _ => 0,
        };
        folder.write("0/0.bin", &tile(distance, component));
        let atlas = TideAtlas::open(&folder.0).unwrap().unwrap();

        let open_sea = atlas.place(87.5, -179.75).unwrap();
        assert!((open_sea.in_phase_m[M2] - 2.525).abs() < 1e-9);
        assert_eq!(open_sea.quadrature_m[M2], -30.0);
        assert_eq!(open_sea.model_distance_km, 0.0);

        let shore = atlas.place(89.5, -179.5).unwrap();
        let expected = (0.0 + 1.0 + 1.1) / 3.0;
        assert!((shore.in_phase_m[M2] - expected).abs() < 1e-9);
        assert!((shore.model_distance_km - 40.0 / 3.0).abs() < 1e-9);

        assert!(atlas.place(89.5, -176.5).is_none());
        assert!(atlas.place(0.0, 0.0).is_none());
        assert_eq!(atlas.place(87.5, 180.25), atlas.place(87.5, -179.75));
        assert!(atlas.place(-90.0, 180.0).is_none());
    }

    #[test]
    fn falls_back_to_the_equilibrium_tide_without_data() {
        let folder = Folder::new();
        assert!(TideAtlas::open(&folder.0).unwrap().is_none());
        folder.write("metadata.json", &metadata(&CONSTITUENTS));
        folder.write("22/22.bin", b"lixo");
        let atlas = TideAtlas::open(&folder.0).unwrap().unwrap();
        let when = instant(2026, 8, 12, 3, 0);
        for (latitude, longitude) in [(0.5, -91.5), (0.0, 0.0)] {
            assert!(atlas.place(latitude, longitude).is_none());
            assert_eq!(
                atlas.height_m(latitude, longitude, when),
                EquilibriumTide.height_m(latitude, longitude, when)
            );
        }
    }

    #[test]
    fn rejects_metadata_of_another_format() {
        let folder = Folder::new();
        folder.write("metadata.json", &metadata(&["M2", "S2"]));
        assert!(matches!(
            TideAtlas::open(&folder.0),
            Err(DataError::InvalidMetadata { .. })
        ));
    }

    struct Port {
        name: &'static str,
        latitude: f64,
        longitude: f64,
        utc_offset_hours: i32,
        height_tolerance_m: f64,
        time_tolerance_minutes: i32,
        extremes: [(u32, u32, u32, u32, f64); 8],
    }

    const RECIFE_TABLE_MEAN_LEVEL_M: f64 = 1.28;
    const PORTS: [Port; 3] = [
        Port {
            name: "Recife, Marinha do Brasil (DHN), Tábuas das Marés 2026, carta 902",
            latitude: -8.056_67,
            longitude: -34.868_33,
            utc_offset_hours: -3,
            height_tolerance_m: 0.12,
            time_tolerance_minutes: 25,
            extremes: [
                (3, 20, 4, 44, 2.45 - RECIFE_TABLE_MEAN_LEVEL_M),
                (3, 20, 10, 47, 0.08 - RECIFE_TABLE_MEAN_LEVEL_M),
                (3, 20, 17, 1, 2.57 - RECIFE_TABLE_MEAN_LEVEL_M),
                (3, 20, 23, 12, 0.10 - RECIFE_TABLE_MEAN_LEVEL_M),
                (6, 8, 3, 12, 0.81 - RECIFE_TABLE_MEAN_LEVEL_M),
                (6, 8, 9, 32, 1.90 - RECIFE_TABLE_MEAN_LEVEL_M),
                (12, 24, 3, 53, 2.37 - RECIFE_TABLE_MEAN_LEVEL_M),
                (12, 24, 10, 2, 0.27 - RECIFE_TABLE_MEAN_LEVEL_M),
            ],
        },
        Port {
            name: "Honolulu, NOAA CO-OPS 1612340, 2026",
            latitude: 21.303_333,
            longitude: -157.864_53,
            utc_offset_hours: 0,
            height_tolerance_m: 0.12,
            time_tolerance_minutes: 75,
            extremes: [
                (3, 20, 2, 49, 0.246),
                (3, 20, 9, 1, -0.237),
                (3, 20, 14, 42, 0.142),
                (3, 20, 20, 48, -0.338),
                (8, 13, 2, 12, 0.505),
                (8, 13, 9, 5, -0.213),
                (8, 13, 14, 30, 0.116),
                (8, 13, 19, 58, -0.232),
            ],
        },
        Port {
            name: "Boston, NOAA CO-OPS 8443970, 2026",
            latitude: 42.353_89,
            longitude: -71.050_28,
            utc_offset_hours: 0,
            height_tolerance_m: 0.25,
            time_tolerance_minutes: 20,
            extremes: [
                (3, 20, 4, 33, 1.659),
                (3, 20, 10, 48, -1.874),
                (3, 20, 16, 58, 1.620),
                (3, 20, 23, 6, -1.772),
                (8, 13, 3, 43, 1.887),
                (8, 13, 10, 7, -1.852),
                (8, 13, 16, 21, 1.539),
                (8, 13, 22, 21, -1.646),
            ],
        },
    ];

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_atlas_matches_official_tide_tables() {
        let atlas = published_atlas();
        for port in PORTS {
            let place = atlas.place(port.latitude, port.longitude).unwrap();
            println!("{}, {:.0} km", port.name, place.model_distance_km);
            for (month, day, hour, minute, expected) in port.extremes {
                let official = instant(2026, month, day, hour, minute)
                    .plus_seconds(f64::from(-3600 * port.utc_offset_hours));
                let (minutes, height) = (-90_i32..=90)
                    .map(|minutes| {
                        let when = official.plus_seconds(f64::from(60 * minutes));
                        (minutes, place.height_m(&TidalForcing::at(when)))
                    })
                    .max_by(|a, b| (a.1 * expected).total_cmp(&(b.1 * expected)))
                    .unwrap();
                println!("{month:02}-{day:02} {expected:+.2} m: {height:+.2} m, {minutes:+} min");
                assert!((height - expected).abs() < port.height_tolerance_m);
                assert!(minutes.abs() < port.time_tolerance_minutes);
            }
        }
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_lowest_tides_of_a_nodal_cycle_stay_above_one_and_a_half_metres_down() {
        let atlas = published_atlas();
        let start = instant(2020, 1, 1, 0, 0);
        let forcings: Vec<_> = (0..19 * 366 * 96)
            .map(|step| TidalForcing::at(start.plus_seconds(f64::from(step) * 900.0)))
            .collect();
        for (name, latitude, longitude) in [
            ("Recife", -8.056_67, -34.868_33),
            ("Fernando de Noronha", -3.833, -32.4),
        ] {
            let place = atlas.place(latitude, longitude).unwrap();
            let heights = || forcings.iter().map(|forcing| place.height_m(forcing));
            let (lowest, highest) = (
                heights().fold(f64::MAX, f64::min),
                heights().fold(f64::MIN, f64::max),
            );
            println!("{name}: {lowest:.2} m a {highest:+.2} m");
            assert!(lowest > -1.5 && lowest < -1.1, "{name}: {lowest}");
        }
    }
}
