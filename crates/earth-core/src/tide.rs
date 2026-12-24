use glam::DVec3;

use crate::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M};
use crate::solar::{Body, SolarSystem};
use crate::time::Instant;

const MOON_TO_EARTH_MASS: f64 = 0.012_300_037_1;
const SUN_TO_EARTH_MASS: f64 = 332_946.048_7;
const LOVE_NUMBER_POTENTIAL_K2: f64 = 0.302;
const LOVE_NUMBER_DISPLACEMENT_H2: f64 = 0.609;
const SOLID_EARTH_FACTOR: f64 = 1.0 + LOVE_NUMBER_POTENTIAL_K2 - LOVE_NUMBER_DISPLACEMENT_H2;
const TREND_INTERVAL_SECONDS: f64 = 300.0;
const ALIGNMENT_THRESHOLD: f64 = 0.5;

pub trait TideModel {
    fn height_m(&self, latitude_deg: f64, longitude_deg: f64, instant: Instant) -> f64;

    fn is_rising(&self, latitude_deg: f64, longitude_deg: f64, instant: Instant) -> bool {
        let later = instant.plus_seconds(TREND_INTERVAL_SECONDS);
        self.height_m(latitude_deg, longitude_deg, later)
            > self.height_m(latitude_deg, longitude_deg, instant)
    }
}

pub struct EquilibriumTide;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TideCycle {
    Spring,
    Intermediate,
    Neap,
}

impl TideModel for EquilibriumTide {
    fn height_m(&self, latitude_deg: f64, longitude_deg: f64, instant: Instant) -> f64 {
        let zenith = Geodetic::new(latitude_deg, longitude_deg, 0.0).up();
        let system = SolarSystem::at(instant, 0);
        SOLID_EARTH_FACTOR
            * (degree_two_height(zenith, system.position(Body::Moon), MOON_TO_EARTH_MASS)
                + degree_two_height(zenith, system.position(Body::Sun), SUN_TO_EARTH_MASS))
    }
}

impl TideCycle {
    pub fn at(system: &SolarSystem) -> Self {
        let alignment = (2.0 * system.moon_elongation_deg().to_radians()).cos();
        if alignment > ALIGNMENT_THRESHOLD {
            Self::Spring
        } else if alignment < -ALIGNMENT_THRESHOLD {
            Self::Neap
        } else {
            Self::Intermediate
        }
    }
}

fn degree_two_height(zenith: DVec3, body: DVec3, mass_ratio: f64) -> f64 {
    let distance = body.length();
    let cos_zenith_angle = zenith.dot(body) / distance;
    let legendre = (3.0 * cos_zenith_angle * cos_zenith_angle - 1.0) / 2.0;
    mass_ratio * SEMI_MAJOR_AXIS_M * (SEMI_MAJOR_AXIS_M / distance).powi(3) * legendre
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::CivilTime;

    fn day(year: i64, month: u32, day: u32) -> Instant {
        Instant::from_civil(CivilTime {
            year,
            month,
            day,
            hour: 0,
            minute: 0,
        })
    }

    fn daily_heights(start: Instant) -> Vec<f64> {
        (0..=149)
            .map(|step| {
                let instant = start.plus_seconds(f64::from(step) * 600.0);
                EquilibriumTide.height_m(0.0, -30.0, instant)
            })
            .collect()
    }

    fn daily_range(start: Instant) -> f64 {
        let heights = daily_heights(start);
        heights.iter().copied().fold(f64::MIN, f64::max)
            - heights.iter().copied().fold(f64::MAX, f64::min)
    }

    #[test]
    fn has_two_highs_a_day_well_under_one_metre() {
        for start in [day(2026, 8, 12), day(2026, 8, 20), day(2026, 12, 24)] {
            let heights = daily_heights(start);
            let highs = heights
                .windows(3)
                .filter(|w| w[1] > w[0] && w[1] >= w[2])
                .count();
            assert_eq!(highs, 2);
            assert!(heights.iter().all(|height| height.abs() < 0.6));
        }
    }

    #[test]
    fn spring_range_exceeds_neap_range() {
        let new_moon = daily_range(day(2026, 8, 12));
        let first_quarter = daily_range(day(2026, 8, 20));
        let full_moon = daily_range(day(2026, 8, 28));
        assert!(new_moon > first_quarter * 1.5, "{new_moon} {first_quarter}");
        assert!(
            full_moon > first_quarter * 1.5,
            "{full_moon} {first_quarter}"
        );
    }

    #[test]
    fn names_the_cycle_from_the_moon_phase() {
        let cycle = |instant| TideCycle::at(&SolarSystem::at(instant, 0));
        assert_eq!(cycle(day(2026, 8, 12)), TideCycle::Spring);
        assert_eq!(cycle(day(2026, 8, 28)), TideCycle::Spring);
        assert_eq!(cycle(day(2026, 8, 20)), TideCycle::Neap);
        assert_eq!(cycle(day(2026, 8, 6)), TideCycle::Neap);
    }

    #[test]
    fn mean_lunar_amplitude_matches_theory() {
        let moon = DVec3::X * 384_400_000.0;
        let high = degree_two_height(DVec3::X, moon, MOON_TO_EARTH_MASS);
        let low = degree_two_height(DVec3::Y, moon, MOON_TO_EARTH_MASS);
        assert!((high - 0.358).abs() < 0.002, "{high}");
        assert!((low + 0.179).abs() < 0.001, "{low}");
    }
}
