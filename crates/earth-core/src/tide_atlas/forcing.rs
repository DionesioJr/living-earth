use super::{CONSTITUENT_COUNT, INFERRED_COUNT, INFERRED_WEIGHTS, K2, M2, N2};
use crate::time::Instant;

const SECONDS_PER_DAY: f64 = 86_400.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TidalPlace {
    pub model_distance_km: f64,
    pub(super) in_phase_m: [f64; CONSTITUENT_COUNT],
    pub(super) quadrature_m: [f64; CONSTITUENT_COUNT],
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
    pub(super) cosine: [f64; CONSTITUENT_COUNT],
    pub(super) sine: [f64; CONSTITUENT_COUNT],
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

pub(super) struct Term {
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

    pub(super) fn components(&self) -> (f64, f64) {
        let (sin, cos) = self.angle.sin_cos();
        (self.factor * sin, self.factor * cos)
    }
}

pub(super) struct MeanLongitudes {
    solar_time: f64,
    moon: f64,
    sun: f64,
    lunar_perigee: f64,
    lunar_node: f64,
    solar_perigee: f64,
}

impl MeanLongitudes {
    pub(super) fn at(instant: Instant) -> Self {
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

pub(super) struct NodalCorrections {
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
    pub(super) fn at(longitudes: &MeanLongitudes) -> Self {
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

pub(super) fn major_terms(
    l: &MeanLongitudes,
    nodal: &NodalCorrections,
) -> [Term; CONSTITUENT_COUNT] {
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

pub(super) fn inferred_terms(
    l: &MeanLongitudes,
    nodal: &NodalCorrections,
) -> [Term; INFERRED_COUNT] {
    let (t, s, h, p) = (l.solar_time, l.moon, l.sun, l.lunar_perigee);
    let lunar = nodal.lunar_semidiurnal;
    [
        Term::new(2.0 * t - 4.0 * s + 4.0 * h, lunar),
        Term::new(2.0 * t - 3.0 * s + 4.0 * h - p, lunar),
        Term::new(2.0 * t - s + p + 180.0, lunar),
        Term::new(2.0 * t - s + 2.0 * h - p + 180.0, nodal.smaller_elliptic),
    ]
}
