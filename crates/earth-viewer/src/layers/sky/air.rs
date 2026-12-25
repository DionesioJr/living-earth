use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3, Vec4};

use super::luts::LutParams;

const EARTH_AXIS_RATIO: f64 = 1.003_364_1;
const EQUATORIAL_RADIUS_KM: f64 = 6378.137;
const BOTTOM_RADIUS_KM: f64 = 6360.0;
const LOWEST_EYE_KM: f64 = 0.002;
const RAYLEIGH_PER_KM: Vec3 = Vec3::new(0.005802, 0.013558, 0.033100);
const MIE_PER_KM: f32 = 0.004440;
const RAYLEIGH_SCALE_KM: f64 = 8.0;
const MIE_SCALE_KM: f64 = 1.2;
const SURFACE_HAZE_BELOW_M: f64 = 6_000.0;
const SPACE_VIEW_ABOVE_M: f64 = 40_000.0;
const SPACE_EXPOSURE: f64 = 16.0;
const LOW_SUN_GAIN: f64 = 0.8;
const TWILIGHT_STARTS_BELOW: f64 = 0.02;
const TWILIGHT_SPAN: f64 = 0.14;
const TWILIGHT_STEEPNESS: f64 = 36.0;
const MOONLIGHT: f64 = 0.008;
const FEWEST_STEPS: f64 = 8.0;
const MOST_STEPS: f64 = 24.0;
const STEPS_PER_REACH: f64 = 14.0;

pub struct AirInput {
    pub eye: DVec3,
    pub height_m: f64,
    pub up: DVec3,
    pub forward: DVec3,
    pub screen_up: DVec3,
    pub sun: DVec3,
    pub uses_real_sun: bool,
    pub artificial_sun: DVec3,
    pub moon: DVec3,
    pub moon_light: f64,
    pub haze_density: f64,
    pub reach: Option<f64>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct AirUniform {
    extinction: Vec4,
    planet_eye: Vec4,
    sun: Vec4,
    view: Vec4,
}

#[derive(Clone, Copy)]
pub struct Air {
    pub uniform: AirUniform,
    pub(super) luts: Option<LutParams>,
}

pub fn air(input: &AirInput) -> Air {
    let Some(reach) = input.reach else {
        let uniform = AirUniform {
            extinction: Vec3::splat(input.haze_density as f32).extend(0.0),
            planet_eye: Vec4::ZERO,
            sun: Vec4::ZERO,
            view: Vec4::ZERO,
        };
        return Air {
            uniform,
            luts: None,
        };
    };
    let height_km = (input.height_m / 1000.0).max(LOWEST_EYE_KM);
    let radius = (BOTTOM_RADIUS_KM + height_km) as f32;
    let sun = if input.uses_real_sun {
        input.sun
    } else {
        input.artificial_sun
    };
    let space = smoothstep(SURFACE_HAZE_BELOW_M, SPACE_VIEW_ABOVE_M, input.height_m);
    let sun_cosine = input.up.dot(sun);
    let twilight = (TWILIGHT_STARTS_BELOW - sun_cosine).clamp(0.0, TWILIGHT_SPAN);
    let low_sun = 1.0 + LOW_SUN_GAIN * (1.0 - smoothstep(0.0, 0.35, sun_cosine));
    let dusk = low_sun * (twilight * TWILIGHT_STEEPNESS).exp();
    let exposure = SPACE_EXPOSURE * (dusk + (1.0 - dusk) * space);
    let moon_strength = if input.uses_real_sun {
        MOONLIGHT / dusk * input.moon_light.powi(3) * (1.0 - smoothstep(-0.2, 0.0, sun_cosine))
    } else {
        0.0
    };
    let column = |scale: f64| {
        let ratio = height_km / scale;
        (-(-ratio).exp_m1() / ratio) as f32
    };
    let per_km = RAYLEIGH_PER_KM * column(RAYLEIGH_SCALE_KM) + MIE_PER_KM * column(MIE_SCALE_KM);
    let extinction = per_km * ((1.0 - space) / 1000.0) as f32;
    let steps = (STEPS_PER_REACH * reach).clamp(FEWEST_STEPS, MOST_STEPS);
    let eye = input.eye
        * DVec3::new(1.0, 1.0, EARTH_AXIS_RATIO)
        * (BOTTOM_RADIUS_KM / EQUATORIAL_RADIUS_KM / 1000.0);
    let level =
        |direction: DVec3| (direction - input.up * input.up.dot(direction)).normalize_or_zero();
    let heading = level(input.forward + input.screen_up);
    let toward = |light: DVec3| heading.dot(level(light)) as f32;
    let uniform = AirUniform {
        extinction: extinction.extend(1.0),
        planet_eye: eye.as_vec3().extend(radius),
        sun: sun.as_vec3().extend(moon_strength as f32),
        view: Vec4::new(space as f32, exposure as f32, steps as f32, 0.0),
    };
    let luts = LutParams {
        radius,
        sun_cosine: sun_cosine as f32,
        moon_cosine: input.up.dot(input.moon) as f32,
        exposure: exposure as f32,
        forward_sun: toward(sun),
        forward_moon: toward(input.moon),
        moon_strength: moon_strength as f32,
        padding: 0.0,
    };
    Air {
        uniform,
        luts: Some(luts),
    }
}

fn smoothstep(from: f64, to: f64, value: f64) -> f64 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(height_m: f64, reach: Option<f64>) -> AirInput {
        AirInput {
            eye: DVec3::X * (6_378_137.0 + height_m),
            height_m,
            up: DVec3::X,
            forward: DVec3::Y,
            screen_up: DVec3::X,
            sun: DVec3::X,
            uses_real_sun: true,
            artificial_sun: DVec3::Z,
            moon: -DVec3::X,
            moon_light: 1.0,
            haze_density: 4.0e-6,
            reach,
        }
    }

    #[test]
    fn keeps_the_plain_haze_when_the_physical_sky_is_off() {
        let air = air(&input(10.0, None));
        assert_eq!(
            air.uniform.extinction,
            Vec4::new(4.0e-6, 4.0e-6, 4.0e-6, 0.0)
        );
        assert!(air.luts.is_none());
    }

    #[test]
    fn surface_haze_reddens_light_and_leaves_in_space() {
        let ground = air(&input(10.0, Some(1.0))).uniform.extinction;
        assert!(ground.x < ground.y && ground.y < ground.z);
        let orbit = air(&input(400_000.0, Some(1.0))).uniform;
        assert_eq!(orbit.extinction.truncate(), Vec3::ZERO);
        assert_eq!(orbit.view.x, 1.0);
    }

    #[test]
    fn march_follows_the_quality_reach() {
        let steps = |reach| air(&input(1e5, Some(reach))).uniform.view.z;
        assert_eq!((steps(0.4), steps(1.0), steps(2.0)), (8.0, 14.0, 24.0));
    }

    #[test]
    fn moonlight_only_at_night() {
        assert_eq!(air(&input(10.0, Some(1.0))).uniform.sun.w, 0.0);
        let night = AirInput {
            sun: -DVec3::X,
            ..input(10.0, Some(1.0))
        };
        assert!(air(&night).uniform.sun.w > 0.0);
    }
}
