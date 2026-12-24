use std::f64::consts::TAU;

use glam::{DMat3, DVec3};

use crate::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M};
use crate::time::Instant;

pub const ASTRONOMICAL_UNIT_M: f64 = 149_597_870_700.0;
pub const FIRST_VALID_YEAR: i64 = 1800;
pub const LAST_VALID_YEAR: i64 = 2050;

const EARTH_TO_MOON_MASS_RATIO: f64 = 81.300_57;
const PRECESSION_DEG_PER_CENTURY: f64 = 1.396_971;
const SATURN_POLE_RIGHT_ASCENSION_DEG: f64 = 40.589;
const SATURN_POLE_DECLINATION_DEG: f64 = 83.537;
const PRINCIPAL_PHASE_HALF_WIDTH_DEG: f64 = 6.1;
const MOON_REVOLUTION_DAYS: f64 = 27.321_661;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Sun,
    Mercury,
    Venus,
    Earth,
    Mars,
    Jupiter,
    Saturn,
    Uranus,
    Neptune,
    Moon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoonPhase {
    New,
    WaxingCrescent,
    FirstQuarter,
    WaxingGibbous,
    Full,
    WaningGibbous,
    LastQuarter,
    WaningCrescent,
}

struct Elements {
    base: [f64; 6],
    rate: [f64; 6],
}

const PLANETS: [(Body, Elements); 8] = [
    (
        Body::Mercury,
        Elements {
            base: [
                0.38709927,
                0.20563593,
                7.00497902,
                252.25032350,
                77.45779628,
                48.33076593,
            ],
            rate: [
                0.00000037,
                0.00001906,
                -0.00594749,
                149472.67411175,
                0.16047689,
                -0.12534081,
            ],
        },
    ),
    (
        Body::Venus,
        Elements {
            base: [
                0.72333566,
                0.00677672,
                3.39467605,
                181.97909950,
                131.60246718,
                76.67984255,
            ],
            rate: [
                0.00000390,
                -0.00004107,
                -0.00078890,
                58517.81538729,
                0.00268329,
                -0.27769418,
            ],
        },
    ),
    (
        Body::Earth,
        Elements {
            base: [
                1.00000261,
                0.01671123,
                -0.00001531,
                100.46457166,
                102.93768193,
                0.0,
            ],
            rate: [
                0.00000562,
                -0.00004392,
                -0.01294668,
                35999.37244981,
                0.32327364,
                0.0,
            ],
        },
    ),
    (
        Body::Mars,
        Elements {
            base: [
                1.52371034,
                0.09339410,
                1.84969142,
                -4.55343205,
                -23.94362959,
                49.55953891,
            ],
            rate: [
                0.00001847,
                0.00007882,
                -0.00813131,
                19140.30268499,
                0.44441088,
                -0.29257343,
            ],
        },
    ),
    (
        Body::Jupiter,
        Elements {
            base: [
                5.20288700,
                0.04838624,
                1.30439695,
                34.39644051,
                14.72847983,
                100.47390909,
            ],
            rate: [
                -0.00011607,
                -0.00013253,
                -0.00183714,
                3034.74612775,
                0.21252668,
                0.20469106,
            ],
        },
    ),
    (
        Body::Saturn,
        Elements {
            base: [
                9.53667594,
                0.05386179,
                2.48599187,
                49.95424423,
                92.59887831,
                113.66242448,
            ],
            rate: [
                -0.00125060,
                -0.00050991,
                0.00193609,
                1222.49362201,
                -0.41897216,
                -0.28867794,
            ],
        },
    ),
    (
        Body::Uranus,
        Elements {
            base: [
                19.18916464,
                0.04725744,
                0.77263783,
                313.23810451,
                170.95427630,
                74.01692503,
            ],
            rate: [
                -0.00196176,
                -0.00004397,
                -0.00242939,
                428.48202785,
                0.40805281,
                0.04240589,
            ],
        },
    ),
    (
        Body::Neptune,
        Elements {
            base: [
                30.06992276,
                0.00859048,
                1.77004347,
                -55.12002969,
                44.96476227,
                131.78422574,
            ],
            rate: [
                0.00026291,
                0.00005105,
                0.00035372,
                218.45945325,
                -0.32241464,
                -0.00508664,
            ],
        },
    ),
];

impl Body {
    pub const ALL: [Body; 10] = [
        Body::Sun,
        Body::Mercury,
        Body::Venus,
        Body::Earth,
        Body::Mars,
        Body::Jupiter,
        Body::Saturn,
        Body::Uranus,
        Body::Neptune,
        Body::Moon,
    ];

    pub fn mean_radius_m(self) -> f64 {
        match self {
            Body::Sun => 695_700_000.0,
            Body::Mercury => 2_439_400.0,
            Body::Venus => 6_051_800.0,
            Body::Earth => 6_371_008.4,
            Body::Mars => 3_389_500.0,
            Body::Jupiter => 69_911_000.0,
            Body::Saturn => 58_232_000.0,
            Body::Uranus => 25_362_000.0,
            Body::Neptune => 24_622_000.0,
            Body::Moon => 1_737_400.0,
        }
    }
}

pub struct SolarSystem {
    pub bodies: [(Body, DVec3); 10],
    pub orbits: Vec<(Body, Vec<DVec3>)>,
    pub ecliptic_north: DVec3,
    pub saturn_pole: DVec3,
}

impl SolarSystem {
    pub fn at(instant: Instant, orbit_segments: usize) -> Self {
        let centuries = instant.centuries_since_j2000();
        let to_earth_fixed = ecliptic_of_date_to_earth_fixed(instant);
        let precession =
            DMat3::from_rotation_z((PRECESSION_DEG_PER_CENTURY * centuries).to_radians());
        let moon = moon_ecliptic_of_date(centuries);
        let heliocentric = |elements: &Elements, anomaly_offset: f64| {
            precession * elements.position(centuries, anomaly_offset)
        };
        let earth_offset = moon / (1.0 + EARTH_TO_MOON_MASS_RATIO);
        let earth = heliocentric(&PLANETS[2].1, 0.0) - earth_offset;

        let bodies = Body::ALL.map(|body| {
            let geocentric = match body {
                Body::Sun => -earth,
                Body::Earth => DVec3::ZERO,
                Body::Moon => moon,
                _ => PLANETS
                    .iter()
                    .find(|(candidate, _)| *candidate == body)
                    .map(|(_, elements)| heliocentric(elements, 0.0) - earth)
                    .unwrap_or_default(),
            };
            (body, to_earth_fixed * geocentric)
        });
        let mut orbits: Vec<_> = PLANETS
            .iter()
            .filter(|_| orbit_segments > 0)
            .map(|(body, elements)| {
                let points = (0..=orbit_segments)
                    .map(|index| {
                        let offset = TAU * index as f64 / orbit_segments as f64;
                        to_earth_fixed * (heliocentric(elements, offset) - earth)
                    })
                    .collect();
                (*body, points)
            })
            .collect();
        if orbit_segments > 0 {
            let period = MOON_REVOLUTION_DAYS / 36_525.0;
            let at_phase = |phase: f64| moon_ecliptic_of_date(centuries + period * phase);
            let closing_gap = at_phase(-0.5) - at_phase(0.5);
            let points = (0..=orbit_segments)
                .map(|index| {
                    let phase = index as f64 / orbit_segments as f64 - 0.5;
                    to_earth_fixed * (at_phase(phase) + closing_gap * phase)
                })
                .collect();
            orbits.push((Body::Moon, points));
        }
        let saturn_pole = DMat3::from_rotation_z(-greenwich_sidereal_angle(instant))
            * Geodetic::new(
                SATURN_POLE_DECLINATION_DEG,
                SATURN_POLE_RIGHT_ASCENSION_DEG,
                0.0,
            )
            .up();
        Self {
            bodies,
            orbits,
            ecliptic_north: to_earth_fixed * DVec3::Z,
            saturn_pole,
        }
    }

    pub fn position(&self, body: Body) -> DVec3 {
        self.bodies[body as usize].1
    }

    pub fn moon_elongation_deg(&self) -> f64 {
        let on_ecliptic = |body| self.position(body).reject_from(self.ecliptic_north);
        let (sun, moon) = (on_ecliptic(Body::Sun), on_ecliptic(Body::Moon));
        sun.cross(moon)
            .dot(self.ecliptic_north)
            .atan2(sun.dot(moon))
            .to_degrees()
            .rem_euclid(360.0)
    }

    pub fn moon_illuminated_fraction(&self) -> f64 {
        let moon = self.position(Body::Moon);
        let to_sun = self.position(Body::Sun) - moon;
        (1.0 + to_sun.angle_between(-moon).cos()) / 2.0
    }

    pub fn moon_phase(&self) -> MoonPhase {
        let elongation = self.moon_elongation_deg();
        let quarter = (elongation / 90.0).round();
        let is_principal = (elongation - quarter * 90.0).abs() < PRINCIPAL_PHASE_HALF_WIDTH_DEG;
        match (is_principal, quarter as u8 % 4) {
            (true, 0) => MoonPhase::New,
            (true, 1) => MoonPhase::FirstQuarter,
            (true, 2) => MoonPhase::Full,
            (true, _) => MoonPhase::LastQuarter,
            _ if elongation < 90.0 => MoonPhase::WaxingCrescent,
            _ if elongation < 180.0 => MoonPhase::WaxingGibbous,
            _ if elongation < 270.0 => MoonPhase::WaningGibbous,
            _ => MoonPhase::WaningCrescent,
        }
    }

    pub fn local_solar_hour(&self, longitude_deg: f64) -> f64 {
        let subsolar = Geodetic::from_direction(self.position(Body::Sun)).longitude_deg;
        (12.0 + (longitude_deg - subsolar) / 15.0).rem_euclid(24.0)
    }
}

impl Elements {
    fn position(&self, centuries: f64, eccentric_anomaly_offset: f64) -> DVec3 {
        let [
            semi_major,
            eccentricity,
            inclination,
            mean_longitude,
            perihelion,
            node,
        ] = std::array::from_fn(|i| self.base[i] + self.rate[i] * centuries);
        let mean_anomaly = (mean_longitude - perihelion).to_radians().rem_euclid(TAU);
        let mut eccentric_anomaly = mean_anomaly + eccentricity * mean_anomaly.sin();
        for _ in 0..8 {
            eccentric_anomaly -=
                (eccentric_anomaly - eccentricity * eccentric_anomaly.sin() - mean_anomaly)
                    / (1.0 - eccentricity * eccentric_anomaly.cos());
        }
        let (sin_e, cos_e) = (eccentric_anomaly + eccentric_anomaly_offset).sin_cos();
        let in_plane = DVec3::new(
            semi_major * (cos_e - eccentricity),
            semi_major * (1.0 - eccentricity * eccentricity).sqrt() * sin_e,
            0.0,
        );
        DMat3::from_rotation_z(node.to_radians())
            * DMat3::from_rotation_x(inclination.to_radians())
            * DMat3::from_rotation_z((perihelion - node).to_radians())
            * in_plane
            * ASTRONOMICAL_UNIT_M
    }
}

pub fn greenwich_sidereal_angle(instant: Instant) -> f64 {
    let centuries = instant.centuries_since_j2000();
    (280.460_618_37
        + 360.985_647_366_29 * instant.days_since_j2000()
        + 0.000_387_933 * centuries * centuries)
        .rem_euclid(360.0)
        .to_radians()
}

fn ecliptic_of_date_to_earth_fixed(instant: Instant) -> DMat3 {
    let obliquity = 23.439_291 - 0.013_004_2 * instant.centuries_since_j2000();
    DMat3::from_rotation_z(-greenwich_sidereal_angle(instant))
        * DMat3::from_rotation_x(obliquity.to_radians())
}

fn moon_ecliptic_of_date(centuries: f64) -> DVec3 {
    let angle = |base: f64, rate: f64| (base + rate * centuries).to_radians();
    let longitude = 218.32 + 481_267.881 * centuries + 6.29 * angle(135.0, 477_198.87).sin()
        - 1.27 * angle(259.3, -413_335.36).sin()
        + 0.66 * angle(235.7, 890_534.22).sin()
        + 0.21 * angle(269.9, 954_397.74).sin()
        - 0.19 * angle(357.5, 35_999.05).sin()
        - 0.11 * angle(186.5, 966_404.03).sin();
    let latitude = 5.13 * angle(93.3, 483_202.02).sin() + 0.28 * angle(228.2, 960_400.89).sin()
        - 0.28 * angle(318.3, 6_003.15).sin()
        - 0.17 * angle(217.6, -407_332.21).sin();
    let parallax = 0.9508
        + 0.0518 * angle(135.0, 477_198.87).cos()
        + 0.0095 * angle(259.3, -413_335.36).cos()
        + 0.0078 * angle(235.7, 890_534.22).cos()
        + 0.0028 * angle(269.9, 954_397.74).cos();
    let (sin_lon, cos_lon) = longitude.to_radians().sin_cos();
    let (sin_lat, cos_lat) = latitude.to_radians().sin_cos();
    DVec3::new(cos_lat * cos_lon, cos_lat * sin_lon, sin_lat) * SEMI_MAJOR_AXIS_M
        / parallax.to_radians().sin()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::CivilTime;

    fn instant(year: i64, month: u32, day: u32, hour: u32, minute: u32) -> Instant {
        Instant::from_civil(CivilTime {
            year,
            month,
            day,
            hour,
            minute,
        })
    }

    fn sun(when: Instant) -> DVec3 {
        SolarSystem::at(when, 0).position(Body::Sun)
    }

    fn declination(position: DVec3) -> f64 {
        (position.z / position.length()).asin().to_degrees()
    }

    #[test]
    fn earth_sun_distance_follows_the_year() {
        let perihelion = sun(instant(2026, 1, 3, 17, 0)).length() / ASTRONOMICAL_UNIT_M;
        let aphelion = sun(instant(2026, 7, 6, 17, 0)).length() / ASTRONOMICAL_UNIT_M;
        assert!((perihelion - 0.9833).abs() < 2e-4, "{perihelion}");
        assert!((aphelion - 1.0166).abs() < 2e-4, "{aphelion}");
    }

    #[test]
    fn sun_declination_matches_solstices_and_equinoxes() {
        let cases = [
            (instant(2026, 3, 20, 14, 46), 0.0),
            (instant(2026, 6, 21, 8, 25), 23.436),
            (instant(2026, 9, 23, 0, 5), 0.0),
            (instant(2026, 12, 21, 20, 50), -23.436),
        ];
        for (when, expected) in cases {
            let actual = declination(sun(when));
            assert!((actual - expected).abs() < 0.02, "{actual} vs {expected}");
        }
    }

    #[test]
    fn sun_is_over_greenwich_near_noon() {
        let position = Geodetic::from_ecef(sun(instant(2026, 4, 15, 12, 0)));
        assert!(
            position.longitude_deg.abs() < 0.2,
            "{}",
            position.longitude_deg
        );
        let evening = Geodetic::from_ecef(sun(instant(2026, 4, 15, 18, 0)));
        assert!((evening.longitude_deg + 90.0).abs() < 0.2);
    }

    #[test]
    fn moon_matches_meeus_example() {
        let when = instant(1992, 4, 12, 0, 0);
        let moon = moon_ecliptic_of_date(when.centuries_since_j2000());
        let longitude = moon.y.atan2(moon.x).to_degrees();
        assert!((longitude - 133.1627).abs() < 0.4, "{longitude}");
        assert!((declination(moon) + 3.2291).abs() < 0.3);
        assert!((moon.length() - 368_409_700.0).abs() < 1_500_000.0);
    }

    #[test]
    fn planets_stay_within_their_orbits() {
        let system = SolarSystem::at(instant(2026, 12, 24, 0, 0), 64);
        let sun = system.position(Body::Sun);
        let ranges = [
            (Body::Mercury, 0.307, 0.467),
            (Body::Venus, 0.718, 0.729),
            (Body::Mars, 1.381, 1.667),
            (Body::Jupiter, 4.95, 5.46),
            (Body::Saturn, 9.0, 10.1),
            (Body::Uranus, 18.2, 20.1),
            (Body::Neptune, 29.8, 30.4),
        ];
        for (body, min, max) in ranges {
            let distance = (system.position(body) - sun).length() / ASTRONOMICAL_UNIT_M;
            assert!((min..=max).contains(&distance), "{body:?} {distance}");
        }
        for (body, points) in system
            .orbits
            .iter()
            .filter(|(b, _)| !matches!(b, Body::Earth | Body::Moon))
        {
            assert!((points[0] - system.position(*body)).length() < 1.0);
        }
    }

    #[test]
    fn moon_orbit_passes_through_the_moon() {
        let system = SolarSystem::at(instant(2026, 12, 24, 0, 0), 64);
        let (_, points) = system
            .orbits
            .iter()
            .find(|(body, _)| *body == Body::Moon)
            .unwrap();
        assert!((points[32] - system.position(Body::Moon)).length() < 1.0);
        assert!((points[0] - points[64]).length() < 1.0);
    }

    #[test]
    fn moon_phases_match_the_usno_table() {
        use MoonPhase::*;
        let published = [
            (instant(2026, 1, 3, 10, 3), Full, 180.0),
            (instant(2026, 1, 10, 15, 48), LastQuarter, 270.0),
            (instant(2026, 1, 18, 19, 52), New, 0.0),
            (instant(2026, 1, 26, 4, 47), FirstQuarter, 90.0),
            (instant(2026, 8, 6, 2, 21), LastQuarter, 270.0),
            (instant(2026, 8, 12, 17, 37), New, 0.0),
            (instant(2026, 8, 20, 2, 46), FirstQuarter, 90.0),
            (instant(2026, 8, 28, 4, 18), Full, 180.0),
            (instant(2026, 12, 17, 5, 42), FirstQuarter, 90.0),
            (instant(2026, 12, 24, 1, 28), Full, 180.0),
            (instant(2026, 12, 30, 18, 59), LastQuarter, 270.0),
            (instant(2027, 1, 7, 20, 24), New, 0.0),
        ];
        for (when, phase, elongation) in published {
            let system = SolarSystem::at(when, 0);
            assert_eq!(system.moon_phase(), phase);
            let error =
                (system.moon_elongation_deg() - elongation + 180.0).rem_euclid(360.0) - 180.0;
            assert!(error.abs() < 0.4, "{phase:?} {error}");
            let expected = match phase {
                New => 0.0,
                Full => 1.0,
                _ => 0.5,
            };
            assert!((system.moon_illuminated_fraction() - expected).abs() < 0.01);
        }
        let between = SolarSystem::at(instant(2026, 8, 24, 0, 0), 0);
        assert_eq!(between.moon_phase(), WaxingGibbous);
    }

    #[test]
    fn local_solar_hour_follows_longitude() {
        let system = SolarSystem::at(instant(2026, 4, 15, 12, 0), 0);
        assert!((system.local_solar_hour(0.0) - 12.0).abs() < 0.02);
        assert!((system.local_solar_hour(-45.0) - 9.0).abs() < 0.02);
        assert!((system.local_solar_hour(-180.0) - system.local_solar_hour(180.0)).abs() < 1e-9);
    }

    #[test]
    fn poles_point_to_the_right_side() {
        let system = SolarSystem::at(instant(2026, 12, 24, 0, 0), 0);
        let tilt = system.ecliptic_north.angle_between(DVec3::Z).to_degrees();
        assert!((tilt - 23.436).abs() < 0.01, "{tilt}");
        let saturn_tilt = system
            .saturn_pole
            .angle_between(system.ecliptic_north)
            .to_degrees();
        assert!((saturn_tilt - 28.05).abs() < 0.3, "{saturn_tilt}");
        assert!(system.position(Body::Sun).dot(system.ecliptic_north).abs() < 1.0e8);
    }

    #[test]
    fn sidereal_angle_at_j2000() {
        let angle = greenwich_sidereal_angle(instant(2000, 1, 1, 12, 0)).to_degrees();
        assert!((angle - 280.460_618_37).abs() < 1e-6);
    }
}
