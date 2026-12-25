use glam::DVec3;

use super::{Body, SolarSystem};
use crate::geodesy::SEMI_MAJOR_AXIS_M;

const PRINCIPAL_PHASE_HALF_WIDTH_DEG: f64 = 6.1;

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

impl SolarSystem {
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
}

pub(super) fn moon_ecliptic_of_date(centuries: f64) -> DVec3 {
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
