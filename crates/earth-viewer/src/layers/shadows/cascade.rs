use glam::{DVec3, Mat4, Vec4};

pub const CASCADES: usize = 3;
pub const MAP_SIZE: u32 = 2048;
const RADII_M: [f64; CASCADES] = [90.0, 320.0, 1_200.0];
const MARGIN: f64 = 1.2;
const DEPTH_MARGIN_M: f64 = 3_000.0;
const MOVE_SHARE: f64 = 0.15;
const TURN_LIMITS_DEG: [f64; CASCADES] = [0.05, 0.1, 0.25];
const ANCHOR_M: f64 = 2_000.0;
const HIGHEST_VIEWER_M: f64 = 8_000.0;
const HEIGHT_AT_UNIT_SCALE_M: f64 = 60.0;
const MOON_STRENGTH: f64 = 0.25;
const FAINTEST_STRENGTH: f64 = 0.001;

#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub direction: DVec3,
    pub strength: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Cascade {
    pub direction: DVec3,
    right: DVec3,
    up: DVec3,
    center: DVec3,
    pub half_m: f64,
}

fn ramp(start: f64, end: f64, value: f64) -> f64 {
    let t = ((value - start) / (end - start)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn light(sun: DVec3, moon: DVec3, moon_light: f64, up: DVec3) -> Option<Light> {
    let sun_height = up.dot(sun);
    let light = if sun_height > 0.0 {
        Light {
            direction: sun,
            strength: ramp(0.01, 0.12, sun_height),
        }
    } else {
        Light {
            direction: moon,
            strength: MOON_STRENGTH
                * moon_light
                * ramp(0.05, 0.25, up.dot(moon))
                * ramp(0.08, 0.16, -sun_height),
        }
    };
    (light.strength > FAINTEST_STRENGTH).then_some(light)
}

pub fn scale(height_above_ground_m: f64) -> Option<f64> {
    (height_above_ground_m < HIGHEST_VIEWER_M).then(|| {
        let ratio = (height_above_ground_m / HEIGHT_AT_UNIT_SCALE_M).max(1.0);
        ratio.log2().floor().exp2()
    })
}

pub fn half_m(cascade: usize, scale: f64) -> f64 {
    RADII_M[cascade] * scale * MARGIN
}

pub fn casting_range_m(height_above_ground_m: f64) -> f64 {
    scale(height_above_ground_m).map_or(0.0, |scale| 2.0 * half_m(CASCADES - 1, scale))
}

impl Cascade {
    pub fn around(focus: DVec3, half_m: f64, direction: DVec3) -> Self {
        let right = DVec3::Z.cross(direction).normalize();
        let up = direction.cross(right);
        let anchor = (focus / ANCHOR_M).round() * ANCHOR_M;
        let texel = 2.0 * half_m / f64::from(MAP_SIZE);
        let snap = |axis: DVec3| {
            let along = (focus - anchor).dot(axis);
            axis * ((along / texel).round() * texel - along)
        };
        Self {
            direction,
            right,
            up,
            center: focus + snap(right) + snap(up),
            half_m,
        }
    }

    pub fn texel_m(&self) -> f64 {
        2.0 * self.half_m / f64::from(MAP_SIZE)
    }

    pub fn matrix(&self, eye: DVec3) -> Mat4 {
        let depth = 2.0 * (self.half_m + DEPTH_MARGIN_M);
        let offset = eye - self.center;
        let rows = [
            (self.right / self.half_m, 0.0),
            (self.up / self.half_m, 0.0),
            (self.direction / depth, 0.5),
        ]
        .map(|(axis, shift)| axis.as_vec3().extend((offset.dot(axis) + shift) as f32));
        Mat4::from_cols(rows[0], rows[1], rows[2], Vec4::W).transpose()
    }

    pub fn staleness(&self, focus: DVec3, half_m: f64, direction: DVec3, cascade: usize) -> f64 {
        if half_m != self.half_m {
            return f64::INFINITY;
        }
        let turned = self.direction.angle_between(direction).to_degrees();
        let moved = focus - self.center;
        let lateral = moved.dot(self.right).hypot(moved.dot(self.up));
        (turned / TURN_LIMITS_DEG[cascade]).max(lateral / (MOVE_SHARE * half_m))
    }

    pub fn covers(&self, center: DVec3, half: [DVec3; 3]) -> bool {
        let offset = center - self.center;
        [self.right, self.up].iter().all(|axis| {
            let size: f64 = half.iter().map(|side| side.dot(*axis).abs()).sum();
            offset.dot(*axis).abs() <= self.half_m + size
        })
    }

    pub fn reaches(&self, position: DVec3, radius_m: f64) -> bool {
        let offset = position - self.center;
        let reach = self.half_m + radius_m;
        offset.dot(self.right).abs() <= reach && offset.dot(self.up).abs() <= reach
    }
}

#[cfg(test)]
mod tests {
    use earth_core::geodesy::Geodetic;
    use earth_core::solar::{Body, SolarSystem};
    use earth_core::time::{CivilTime, Instant};
    use glam::Vec3;

    use super::*;

    const POLE_M: f64 = 10.0;

    fn sun_at_utc(hour: u32, minute: u32) -> DVec3 {
        let instant = Instant::from_civil(CivilTime {
            year: 2026,
            month: 12,
            day: 25,
            hour,
            minute,
        });
        SolarSystem::at(instant, 0).position(Body::Sun).normalize()
    }

    fn texels(cascade: &Cascade, eye: DVec3, position: DVec3) -> Vec3 {
        let clip = cascade
            .matrix(eye)
            .project_point3((position - eye).as_vec3());
        Vec3::new(
            clip.x * MAP_SIZE as f32 / 2.0,
            clip.y * MAP_SIZE as f32 / 2.0,
            clip.z,
        )
    }

    #[test]
    fn a_pole_casts_the_shadow_the_sun_position_gives() {
        let ground = Geodetic::new(-8.0372, -34.9069, 0.0).enu_frame();
        let eye = ground.to_ecef(DVec3::new(20.0, -30.0, 55.0));
        for (hour, minute) in [(9, 30), (12, 0), (15, 0), (16, 0), (20, 0)] {
            let sun = sun_at_utc(hour, minute);
            let elevation = ground.up.dot(sun).asin();
            let azimuth = ground.east.dot(sun).atan2(ground.north.dot(sun));
            let length = POLE_M / elevation.tan();
            let tip = ground.to_ecef(DVec3::new(
                -length * azimuth.sin(),
                -length * azimuth.cos(),
                0.0,
            ));
            let light = light(sun, -sun, 0.0, ground.up).unwrap();
            let cascade = Cascade::around(ground.origin, half_m(0, 1.0), light.direction);
            let top = texels(&cascade, eye, ground.to_ecef(DVec3::Z * POLE_M));
            let shadow = texels(&cascade, eye, tip);
            println!(
                "{hour:02}:{minute:02} UTC: elevação {:.1}°, azimute {:.1}°, sombra de {length:.2} m para {:.1}°",
                elevation.to_degrees(),
                azimuth.to_degrees().rem_euclid(360.0),
                (azimuth.to_degrees() + 180.0).rem_euclid(360.0),
            );
            assert!(top.truncate().distance(shadow.truncate()) < 0.5);
            assert!(top.z > shadow.z);
        }
    }

    #[test]
    fn shadows_are_longer_early_and_late_than_at_noon() {
        let up = Geodetic::new(-8.0372, -34.9069, 0.0).up();
        let length = |hour, minute| POLE_M / up.dot(sun_at_utc(hour, minute)).asin().tan();
        assert!(length(9, 30) > 2.0 * length(15, 0));
        assert!(length(20, 0) > 4.0 * length(15, 0));
    }

    #[test]
    fn night_has_no_shadow_and_a_bright_moon_a_faint_one() {
        let up = DVec3::X;
        let below = DVec3::new(-1.0, 1.0, 0.0).normalize();
        let above = DVec3::new(1.0, 1.0, 0.0).normalize();
        assert!(light(below, below, 1.0, up).is_none());
        assert!(light(below, above, 0.0, up).is_none());
        let moonlit = light(below, above, 1.0, up).unwrap();
        assert_eq!(moonlit.direction, above);
        assert!(moonlit.strength <= MOON_STRENGTH);
        let noon = light(above, below, 1.0, up).unwrap();
        assert_eq!((noon.direction, noon.strength), (above, 1.0));
    }

    #[test]
    fn a_moving_viewer_shifts_the_map_by_whole_texels() {
        let ground = Geodetic::new(-8.0372, -34.9069, 0.0).enu_frame();
        let sun = sun_at_utc(12, 0);
        let half = half_m(0, 1.0);
        let fixed = ground.to_ecef(DVec3::new(12.0, 7.0, 3.0));
        let first = Cascade::around(ground.origin, half, sun);
        for step in 1..20 {
            let focus = ground.to_ecef(DVec3::new(0.37 * f64::from(step), 0.91, 0.0));
            let next = Cascade::around(focus, half, sun);
            let moved = texels(&next, focus, fixed) - texels(&first, ground.origin, fixed);
            for axis in [moved.x, moved.y] {
                assert!((axis - axis.round()).abs() < 0.02, "{axis}");
            }
        }
    }

    #[test]
    fn redraws_only_after_the_sun_or_the_viewer_moved_enough() {
        let ground = Geodetic::new(-8.0372, -34.9069, 0.0).enu_frame();
        let half = half_m(0, 1.0);
        let sun = sun_at_utc(12, 0);
        let cascade = Cascade::around(ground.origin, half, sun);
        let near = ground.to_ecef(DVec3::X * 5.0);
        assert!(cascade.staleness(near, half, sun_at_utc(12, 0), 0) < 1.0);
        assert!(cascade.staleness(ground.to_ecef(DVec3::X * 40.0), half, sun, 0) > 1.0);
        assert!(cascade.staleness(near, half, sun_at_utc(12, 1), 0) > 1.0);
        assert!(cascade.staleness(near, 2.0 * half, sun, 0).is_infinite());
    }

    #[test]
    fn cascades_grow_in_steps_with_height_and_vanish_from_high_up() {
        assert_eq!(scale(2.0), Some(1.0));
        assert_eq!(scale(55.0), Some(1.0));
        assert_eq!(scale(500.0), Some(8.0));
        assert_eq!(scale(20_000.0), None);
        assert_eq!(casting_range_m(20_000.0), 0.0);
    }
}
