use bytemuck::{Pod, Zeroable};
use earth_core::geodesy::Geodetic;
use glam::{DVec3, Vec3, Vec4};

use super::air::space_share;

use super::table::{self, ROWS};

pub const NOON_EXPOSURE: f64 = 6.5;
pub const NIGHT_EXPOSURE: f64 = 400.0;
const LAMP_EXPOSURE: f64 = 80.0;
const BRIGHTEST_LAMP: f64 = 1.3;
const NOON_ILLUMINANCE: f64 = 1.0;
const ADAPTATION: f64 = 0.72;
const ADAPTATION_SECONDS: f64 = 1.2;
const IMMEDIATE_AFTER_SECONDS: f64 = 0.5;
const FULL_MOON_IRRADIANCE: f64 = 0.0012;
const MOON_COLOR: DVec3 = DVec3::new(1.0, 0.96, 0.92);
const NIGHT_ILLUMINANCE: f64 = 0.00036;
const SUN_KEPT_UNDER_OVERCAST: f64 = 0.5;
const SKY_KEPT_UNDER_OVERCAST: f64 = 0.8;

#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub space: f64,
    pub sun_sine: f64,
    pub moon_sine: f64,
    pub moon_fraction: f64,
    pub overcast: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub exposure: f64,
    pub overcast: f64,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            exposure: NOON_EXPOSURE,
            overcast: 0.0,
        }
    }
}

#[derive(Default)]
pub struct Eye {
    adapted: Option<Light>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LightUniform {
    scene: Vec4,
    moon: Vec4,
    rows: [Vec4; ROWS * 4],
}

pub fn moon_irradiance(fraction: f64) -> f64 {
    FULL_MOON_IRRADIANCE * fraction.clamp(0.0, 1.0).powi(3)
}

fn luminance(color: DVec3) -> f64 {
    color.dot(DVec3::new(0.2126, 0.7152, 0.0722))
}

pub fn illuminance(scene: &Scene) -> f64 {
    let sun = table::at_sine(scene.sun_sine);
    let moon = table::at_sine(scene.moon_sine);
    let cover = scene.overcast.clamp(0.0, 1.0);
    let beam = luminance(sun.sun) * scene.sun_sine.max(0.0);
    let sky = luminance(sun.sky_on_level_ground());
    let moonlit = moon_irradiance(scene.moon_fraction)
        * (luminance(moon.sun) * scene.moon_sine.max(0.0) + luminance(moon.sky_on_level_ground()));
    beam * (1.0 - cover * (1.0 - SUN_KEPT_UNDER_OVERCAST))
        + sky * (1.0 - cover * (1.0 - SKY_KEPT_UNDER_OVERCAST))
        + moonlit
        + NIGHT_ILLUMINANCE
}

pub fn exposure(scene: &Scene) -> f64 {
    let ratio = NOON_ILLUMINANCE / illuminance(scene);
    let seen = (NOON_EXPOSURE * ratio.powf(ADAPTATION)).clamp(NOON_EXPOSURE * 0.9, NIGHT_EXPOSURE);
    seen + (NOON_EXPOSURE - seen) * scene.space
}

impl Eye {
    pub fn watch(
        &mut self,
        sun: DVec3,
        moon: Vec4,
        uses_real_sun: bool,
        place: Geodetic,
        overcast: f64,
        seconds: f64,
    ) -> Light {
        let up = place.up();
        let target = if uses_real_sun {
            Light {
                exposure: exposure(&Scene {
                    space: space_share(place.height_m),
                    sun_sine: up.dot(sun),
                    moon_sine: up.dot(moon.truncate().as_dvec3()),
                    moon_fraction: f64::from(moon.w),
                    overcast,
                }),
                overcast,
            }
        } else {
            Light::default()
        };
        self.adapt(target, seconds)
    }

    fn adapt(&mut self, target: Light, seconds: f64) -> Light {
        let next = match self.adapted {
            Some(before) if seconds < IMMEDIATE_AFTER_SECONDS => {
                let part = 1.0 - (-seconds.max(0.0) / ADAPTATION_SECONDS).exp();
                Light {
                    exposure: before.exposure * (target.exposure / before.exposure).powf(part),
                    overcast: before.overcast + (target.overcast - before.overcast) * part,
                }
            }
            _ => target,
        };
        self.adapted = Some(next);
        next
    }
}

impl LightUniform {
    pub fn new(light: Light, moon_fraction: f64, eye_height_m: f64, space: f64) -> Self {
        let lamp = (light.exposure / LAMP_EXPOSURE).min(BRIGHTEST_LAMP) / light.exposure;
        let moon = (MOON_COLOR * moon_irradiance(moon_fraction)).as_vec3();
        let mut rows = [Vec4::ZERO; ROWS * 4];
        for (row, packed) in table::rows().iter().zip(rows.as_chunks_mut::<4>().0) {
            let colors = [row.sun, row.flat, row.upward, row.sunward];
            for (slot, color) in packed.iter_mut().zip(colors) {
                *slot = color.as_vec3().extend(0.0);
            }
        }
        Self {
            scene: Vec4::new(
                lamp as f32,
                light.overcast as f32,
                eye_height_m.max(0.0) as f32,
                (1.0 - space) as f32,
            ),
            moon: Vec3::extend(moon, 0.0),
            rows,
        }
    }
}

pub fn horizon_radiance(sun: DVec3, up: DVec3, uses_real_sun: bool) -> DVec3 {
    let sine = if uses_real_sun { up.dot(sun) } else { 0.8 };
    let row = table::at_sine(sine);
    (row.flat * 1.2 + row.upward * 0.4) / std::f64::consts::PI
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(degrees: f64) -> f64 {
        degrees.to_radians().sin()
    }

    fn scene(sun_degrees: f64) -> Scene {
        Scene {
            space: 0.0,
            sun_sine: sine(sun_degrees),
            moon_sine: -1.0,
            moon_fraction: 0.0,
            overcast: 0.0,
        }
    }

    #[test]
    fn exposure_is_bounded_and_grows_as_the_light_fails() {
        let levels: Vec<f64> = [90.0, 30.0, 10.0, 0.0, -6.0, -18.0]
            .map(|degrees| exposure(&scene(degrees)))
            .to_vec();
        assert!(
            levels.windows(2).all(|pair| pair[1] >= pair[0]),
            "{levels:?}"
        );
        assert!(
            levels
                .iter()
                .all(|&level| (NOON_EXPOSURE * 0.9..=NIGHT_EXPOSURE).contains(&level))
        );
        assert!(levels[0] < 8.0, "{levels:?}");
        assert!(levels[5] > 20.0 * levels[0], "{levels:?}");
    }

    #[test]
    fn dusk_stays_darker_than_noon_after_adaptation() {
        let seen = |degrees| illuminance(&scene(degrees)) * exposure(&scene(degrees));
        assert!(seen(90.0) > seen(5.0));
        assert!(seen(5.0) > seen(-6.0));
        assert!(seen(-6.0) > seen(-18.0));
    }

    #[test]
    fn moon_light_follows_the_phase_and_the_height() {
        assert_eq!(moon_irradiance(0.0), 0.0);
        assert!(moon_irradiance(1.0) > 6.0 * moon_irradiance(0.5));
        let night = |moon_degrees, moon_fraction| {
            illuminance(&Scene {
                moon_sine: sine(moon_degrees),
                moon_fraction,
                ..scene(-30.0)
            })
        };
        assert!(night(60.0, 1.0) > 2.0 * night(60.0, 0.0));
        assert!(night(60.0, 1.0) > night(10.0, 1.0));
        assert!(night(-10.0, 1.0) / night(-10.0, 0.0) < 1.001);
    }

    #[test]
    fn clouds_dim_the_scene() {
        let overcast = Scene {
            overcast: 1.0,
            ..scene(60.0)
        };
        assert!(illuminance(&overcast) < 0.6 * illuminance(&scene(60.0)));
        assert!(exposure(&overcast) > exposure(&scene(60.0)));
    }

    #[test]
    fn the_eye_adapts_slowly_in_a_window_and_at_once_in_a_picture() {
        let dark = Light {
            exposure: 200.0,
            overcast: 0.0,
        };
        let mut eye = Eye::default();
        eye.adapt(Light::default(), 0.016);
        let next = eye.adapt(dark, 0.016);
        assert!(next.exposure > NOON_EXPOSURE && next.exposure < 8.0);
        assert_eq!(eye.adapt(dark, 1.0), dark);
    }
}
