use std::f64::consts::PI;
use std::sync::OnceLock;

use glam::DVec3;

pub const ROWS: usize = 24;
pub const LOWEST_SINE: f64 = -0.3;

const BOTTOM_KM: f64 = 6360.0;
const TOP_KM: f64 = 6460.0;
const RAYLEIGH: DVec3 = DVec3::new(0.005802, 0.013558, 0.033100);
const MIE_SCATTERING: f64 = 0.003996;
const MIE_EXTINCTION: f64 = 0.004440;
const OZONE: DVec3 = DVec3::new(0.000650, 0.001881, 0.000085);
const MIE_G: f64 = 0.8;
const GROUND_ALBEDO: f64 = 0.15;
const SURFACE_KM: f64 = BOTTOM_KM + 0.01;
const SUN_DISC_SINE: f64 = 0.0047;

const DEPTH_HEIGHTS: usize = 48;
const DEPTH_ANGLES: usize = 192;
const DEPTH_STEPS: usize = 40;
const BOUNCE_HEIGHTS: usize = 12;
const BOUNCE_SUNS: usize = 24;
const BOUNCE_DIRECTIONS: usize = 48;
const BOUNCE_STEPS: usize = 20;
const SKY_HEIGHTS: usize = 8;
const SKY_TURNS: usize = 12;
const SKY_STEPS: usize = 24;

#[derive(Clone, Copy, Debug, Default)]
pub struct SkyRow {
    pub sun: DVec3,
    pub flat: DVec3,
    pub upward: DVec3,
    pub sunward: DVec3,
}

impl SkyRow {
    pub fn sky_on_level_ground(&self) -> DVec3 {
        self.flat + self.upward
    }

    fn mix(&self, other: &Self, part: f64) -> Self {
        Self {
            sun: self.sun.lerp(other.sun, part),
            flat: self.flat.lerp(other.flat, part),
            upward: self.upward.lerp(other.upward, part),
            sunward: self.sunward.lerp(other.sunward, part),
        }
    }
}

struct Medium {
    rayleigh: DVec3,
    mie: f64,
    extinction: DVec3,
}

fn medium(height_km: f64) -> Medium {
    let rayleigh = RAYLEIGH * (-height_km.max(0.0) / 8.0).exp();
    let dust = (-height_km.max(0.0) / 1.2).exp();
    let ozone = (1.0 - (height_km - 25.0).abs() / 15.0).max(0.0);
    Medium {
        rayleigh,
        mie: MIE_SCATTERING * dust,
        extinction: rayleigh + DVec3::splat(MIE_EXTINCTION * dust) + OZONE * ozone,
    }
}

fn exit(radius: f64, cosine: f64, sphere: f64) -> Option<(f64, f64)> {
    let inside = sphere * sphere - radius * radius * (1.0 - cosine * cosine);
    (inside >= 0.0).then(|| {
        (
            -radius * cosine - inside.sqrt(),
            -radius * cosine + inside.sqrt(),
        )
    })
}

fn path(radius: f64, cosine: f64) -> (f64, bool) {
    match exit(radius, cosine, BOTTOM_KM) {
        Some((near, _)) if near > 0.0 => (near, true),
        _ => (
            exit(radius, cosine, TOP_KM).map_or(0.0, |s| s.1.max(0.0)),
            false,
        ),
    }
}

fn horizon_cosine(radius: f64) -> f64 {
    -(1.0 - (BOTTOM_KM / radius).powi(2)).max(0.0).sqrt()
}

fn integrated_transmittance(radius: f64, cosine: f64) -> DVec3 {
    let length = exit(radius, cosine, TOP_KM).map_or(0.0, |s| s.1.max(0.0));
    let step = length / DEPTH_STEPS as f64;
    let mut depth = DVec3::ZERO;
    for index in 0..DEPTH_STEPS {
        let distance = (index as f64 + 0.5) * step;
        let point =
            (radius * radius + distance * distance + 2.0 * radius * cosine * distance).sqrt();
        depth += medium(point - BOTTOM_KM).extinction * step;
    }
    (-depth).exp()
}

struct Grid {
    heights: usize,
    angles: usize,
    values: Vec<DVec3>,
}

impl Grid {
    fn build(heights: usize, angles: usize, value: impl Fn(f64, f64) -> DVec3) -> Self {
        let values = (0..heights * angles)
            .map(|index| {
                let height = (index / angles) as f64 / (heights - 1) as f64;
                let angle = (index % angles) as f64 / (angles - 1) as f64;
                value(height, angle)
            })
            .collect();
        Self {
            heights,
            angles,
            values,
        }
    }

    fn sample(&self, height: f64, angle: f64) -> DVec3 {
        let y = height.clamp(0.0, 1.0) * (self.heights - 1) as f64;
        let x = angle.clamp(0.0, 1.0) * (self.angles - 1) as f64;
        let (row, column) = (
            (y as usize).min(self.heights - 2),
            (x as usize).min(self.angles - 2),
        );
        let at = |row: usize, column: usize| self.values[row * self.angles + column];
        let low = at(row, column).lerp(at(row, column + 1), x - column as f64);
        let high = at(row + 1, column).lerp(at(row + 1, column + 1), x - column as f64);
        low.lerp(high, y - row as f64)
    }
}

struct Atmosphere {
    depth: Grid,
    bounce: Grid,
}

impl Atmosphere {
    fn new() -> Self {
        let depth = Grid::build(DEPTH_HEIGHTS, DEPTH_ANGLES, |height, angle| {
            let radius = BOTTOM_KM + 0.001 + height * height * (TOP_KM - BOTTOM_KM - 0.002);
            let horizon = horizon_cosine(radius);
            integrated_transmittance(radius, horizon + angle * angle * (1.0 - horizon))
        });
        let mut atmosphere = Self {
            depth,
            bounce: Grid::build(2, 2, |_, _| DVec3::ZERO),
        };
        atmosphere.bounce = Grid::build(BOUNCE_HEIGHTS, BOUNCE_SUNS, |height, angle| {
            let radius = SURFACE_KM + height * height * (TOP_KM - SURFACE_KM - 0.01);
            atmosphere.multiple(radius, angle * 2.0 - 1.0)
        });
        atmosphere
    }

    fn sunlight(&self, radius: f64, cosine: f64) -> DVec3 {
        let horizon = horizon_cosine(radius);
        let lit = smoothstep(horizon - 0.005, horizon + 0.005, cosine);
        if lit <= 0.0 {
            return DVec3::ZERO;
        }
        let height = ((radius - BOTTOM_KM) / (TOP_KM - BOTTOM_KM))
            .max(0.0)
            .sqrt();
        let angle = ((cosine - horizon) / (1.0 - horizon)).max(0.0).sqrt();
        self.depth.sample(height, angle) * lit
    }

    fn multiple(&self, radius: f64, sun_cosine: f64) -> DVec3 {
        let origin = DVec3::new(0.0, 0.0, radius);
        let sun = DVec3::new(
            0.0,
            (1.0 - sun_cosine * sun_cosine).max(0.0).sqrt(),
            sun_cosine,
        );
        let mut second = DVec3::ZERO;
        let mut transfer = DVec3::ZERO;
        for ray in 0..BOUNCE_DIRECTIONS {
            let turn = 2.0 * PI * ray as f64 / 1.618_033_988_7;
            let height = 1.0 - 2.0 * (ray as f64 + 0.5) / BOUNCE_DIRECTIONS as f64;
            let level = (1.0 - height * height).max(0.0).sqrt();
            let direction = DVec3::new(turn.cos() * level, turn.sin() * level, height);
            let (length, hits_ground) = path(radius, height);
            let step = length / BOUNCE_STEPS as f64;
            let mut through = DVec3::ONE;
            for index in 0..BOUNCE_STEPS {
                let point = origin + direction * ((index as f64 + 0.3) * step);
                let point_radius = point.length();
                let air = medium(point_radius - BOTTOM_KM);
                let kept = (-air.extinction * step).exp();
                let scattering = air.rayleigh + DVec3::splat(air.mie);
                let gathered = through * (DVec3::ONE - kept) * scattering / air.extinction;
                let light = self.sunlight(point_radius, point.dot(sun) / point_radius);
                second += gathered * light / (4.0 * PI);
                transfer += gathered;
                through *= kept;
            }
            if hits_ground {
                let cosine = (origin + direction * length).normalize().dot(sun);
                second += through * self.sunlight(SURFACE_KM, cosine) * cosine.max(0.0) * 0.2 / PI;
            }
        }
        let count = BOUNCE_DIRECTIONS as f64;
        second / count / (DVec3::ONE - transfer / count)
    }

    fn radiance(&self, direction: DVec3, sun: DVec3) -> DVec3 {
        let origin = DVec3::new(0.0, 0.0, SURFACE_KM);
        let (length, _) = path(SURFACE_KM, direction.z);
        let cosine = direction.dot(sun);
        let rayleigh = 3.0 / (16.0 * PI) * (1.0 + cosine * cosine);
        let mie = 3.0 / (8.0 * PI) * (1.0 - MIE_G * MIE_G) / (2.0 + MIE_G * MIE_G)
            * (1.0 + cosine * cosine)
            / (1.0 + MIE_G * MIE_G - 2.0 * MIE_G * cosine).powf(1.5);
        let mut through = DVec3::ONE;
        let mut radiance = DVec3::ZERO;
        let mut start = 0.0;
        for index in 0..SKY_STEPS {
            let finish = length * ((index + 1) as f64 / SKY_STEPS as f64).powi(2);
            let step = finish - start;
            let point = origin + direction * (start + 0.3 * step);
            start = finish;
            let radius = point.length();
            let air = medium(radius - BOTTOM_KM);
            let light = point.dot(sun) / radius;
            let height = ((radius - SURFACE_KM) / (TOP_KM - SURFACE_KM - 0.01)).max(0.0);
            let multiple = self.bounce.sample(height.sqrt(), light * 0.5 + 0.5);
            let source = self.sunlight(radius, light)
                * (air.rayleigh * rayleigh + DVec3::splat(air.mie * mie))
                + multiple * (air.rayleigh + DVec3::splat(air.mie));
            let kept = (-air.extinction * step).exp();
            radiance += through * source * (DVec3::ONE - kept) / air.extinction;
            through *= kept;
        }
        radiance
    }

    fn row(&self, sine: f64) -> SkyRow {
        let sun = DVec3::new((1.0 - sine * sine).max(0.0).sqrt(), 0.0, sine);
        let mut total = DVec3::ZERO;
        let mut upward = DVec3::ZERO;
        let mut sunward = DVec3::ZERO;
        for ring in 0..SKY_HEIGHTS {
            let part = (ring as f64 + 0.5) / SKY_HEIGHTS as f64;
            let z = part * part;
            let solid = 2.0 * part / SKY_HEIGHTS as f64 * 2.0 * PI / SKY_TURNS as f64;
            let level = (1.0 - z * z).sqrt();
            for turn in 0..SKY_TURNS {
                let azimuth = (turn as f64 + 0.5) / SKY_TURNS as f64 * PI;
                let direction = DVec3::new(level * azimuth.cos(), level * azimuth.sin(), z);
                let light = self.radiance(direction, sun) * solid;
                total += light;
                upward += light * z;
                sunward += light * direction.x;
            }
        }
        let beam =
            self.sunlight(SURFACE_KM, sine) * smoothstep(-SUN_DISC_SINE, SUN_DISC_SINE, sine);
        let flat = total / 4.0;
        let rising = upward / 2.0;
        let ground = GROUND_ALBEDO * (beam * sine.max(0.0) + flat + rising) / PI;
        SkyRow {
            sun: beam,
            flat: flat + ground * (PI / 2.0),
            upward: rising - ground * (PI / 2.0),
            sunward: sunward / 2.0,
        }
    }
}

fn warped(sine: f64) -> f64 {
    sine.signum() * sine.abs().sqrt()
}

pub fn row_sine(index: usize) -> f64 {
    let low = warped(LOWEST_SINE);
    let value = low + (1.0 - low) * index as f64 / (ROWS - 1) as f64;
    value * value.abs()
}

pub fn rows() -> &'static [SkyRow; ROWS] {
    static TABLE: OnceLock<[SkyRow; ROWS]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let atmosphere = Atmosphere::new();
        std::array::from_fn(|index| atmosphere.row(row_sine(index)))
    })
}

pub fn at_sine(sine: f64) -> SkyRow {
    let low = warped(LOWEST_SINE);
    let place = ((warped(sine.clamp(LOWEST_SINE, 1.0)) - low) / (1.0 - low)) * (ROWS - 1) as f64;
    let index = (place as usize).min(ROWS - 2);
    rows()[index].mix(&rows()[index + 1], place - index as f64)
}

pub fn smoothstep(from: f64, to: f64, value: f64) -> f64 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lum(color: DVec3) -> f64 {
        color.dot(DVec3::new(0.2126, 0.7152, 0.0722))
    }

    #[test]
    #[ignore = "prints the table for calibration"]
    fn print_rows() {
        for degrees in [-12.0_f64, -6.0, -3.0, 0.0, 2.0, 5.0, 10.0, 20.0, 45.0, 90.0] {
            let row = at_sine(degrees.to_radians().sin());
            println!(
                "{degrees}: sun {:.4?} sky {:.5?} flat {:.5} side {:.5} lum {:.5}",
                row.sun.to_array(),
                row.sky_on_level_ground().to_array(),
                lum(row.flat),
                lum(row.sunward),
                lum(row.sun) * degrees.to_radians().sin().max(0.0) + lum(row.sky_on_level_ground()),
            );
        }
    }

    #[test]
    fn noon_sun_is_stronger_and_whiter_than_a_low_sun() {
        let noon = at_sine(1.0).sun;
        let low = at_sine(5.0_f64.to_radians().sin()).sun;
        assert!(lum(noon) > 1.5 * lum(low), "{noon} {low}");
        assert!(noon.z / noon.x > 0.75);
        assert!(low.z / low.x < 0.4, "{low}");
    }

    #[test]
    fn no_sun_below_the_horizon_and_the_sky_fades() {
        let below = at_sine(-3.0_f64.to_radians().sin());
        assert_eq!(below.sun, DVec3::ZERO);
        let level = |degrees: f64| lum(at_sine(degrees.to_radians().sin()).sky_on_level_ground());
        assert!(level(30.0) > level(0.0));
        assert!(level(0.0) > 5.0 * level(-6.0));
        assert!(level(-6.0) > level(-12.0));
    }

    #[test]
    fn walls_see_more_sky_towards_a_low_sun() {
        let low = at_sine(3.0_f64.to_radians().sin());
        assert!(lum(low.sunward) > 0.0);
    }

    #[test]
    fn rows_are_ordered_and_interpolation_returns_them() {
        for index in 1..ROWS {
            assert!(row_sine(index) > row_sine(index - 1));
        }
        let middle = at_sine(row_sine(10));
        assert!((middle.sun - rows()[10].sun).length() < 1.0e-9);
    }
}
