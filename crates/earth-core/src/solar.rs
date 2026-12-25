mod moon;
mod planets;

use std::f64::consts::TAU;

use glam::{DMat3, DVec3};

use crate::geodesy::Geodetic;
use crate::time::Instant;
pub use moon::MoonPhase;
use moon::moon_ecliptic_of_date;
use planets::{Elements, PLANETS};

pub const ASTRONOMICAL_UNIT_M: f64 = 149_597_870_700.0;
pub const FIRST_VALID_YEAR: i64 = 1800;
pub const LAST_VALID_YEAR: i64 = 2050;
const EARTH_TO_MOON_MASS_RATIO: f64 = 81.300_57;
const PRECESSION_DEG_PER_CENTURY: f64 = 1.396_971;
const SATURN_POLE_RIGHT_ASCENSION_DEG: f64 = 40.589;
const SATURN_POLE_DECLINATION_DEG: f64 = 83.537;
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

    pub fn local_solar_hour(&self, longitude_deg: f64) -> f64 {
        let subsolar = Geodetic::from_direction(self.position(Body::Sun)).longitude_deg;
        (12.0 + (longitude_deg - subsolar) / 15.0).rem_euclid(24.0)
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

#[cfg(test)]
mod tests;
