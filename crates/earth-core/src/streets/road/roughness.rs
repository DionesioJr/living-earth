use super::StreetSurface;

const METRES_PER_DEGREE: f64 = 111_000.0;
const POTHOLE_CELL_M: f64 = 6.0;
const POTHOLE_RADIUS_M: f64 = 0.35;
const POTHOLE_DEPTH_M: f64 = 0.04;
const POTHOLE_CHANCE: f64 = 0.05;
const FIRST_POOR_WEAR: u32 = 2;

pub fn bump_m(surface: StreetSurface, wear: u32, latitude: f64, longitude: f64) -> f64 {
    let x = longitude * METRES_PER_DEGREE * latitude.to_radians().cos();
    let y = latitude * METRES_PER_DEGREE;
    let (amplitude, wavelength) = match surface {
        StreetSurface::Asphalt => (0.0015 + 0.0015 * f64::from(wear), 1.2),
        StreetSurface::Concrete | StreetSurface::Sidewalk => (0.003, 1.5),
        StreetSurface::Sett => (0.012, 0.18),
        StreetSurface::Block => (0.005, 0.22),
        StreetSurface::Earth => (0.02, 0.9),
        StreetSurface::Gravel => (0.012, 0.4),
    };
    let rough = amplitude * (noise(x / wavelength, y / wavelength) * 2.0 - 1.0);
    let takes_holes = matches!(surface, StreetSurface::Asphalt | StreetSurface::Earth);
    if !takes_holes || wear < FIRST_POOR_WEAR {
        return rough;
    }
    rough - pothole_m(x, y, wear)
}

fn pothole_m(x: f64, y: f64, wear: u32) -> f64 {
    let cell = [(x / POTHOLE_CELL_M).floor(), (y / POTHOLE_CELL_M).floor()];
    let chance = POTHOLE_CHANCE * f64::from(wear + 1 - FIRST_POOR_WEAR);
    if hashed(cell, 1) >= chance {
        return 0.0;
    }
    let within =
        |salt| POTHOLE_RADIUS_M + hashed(cell, salt) * (POTHOLE_CELL_M - 2.0 * POTHOLE_RADIUS_M);
    let centre = [
        cell[0] * POTHOLE_CELL_M + within(2),
        cell[1] * POTHOLE_CELL_M + within(3),
    ];
    let away = (x - centre[0]).hypot(y - centre[1]) / POTHOLE_RADIUS_M;
    POTHOLE_DEPTH_M * (1.0 - away * away).max(0.0)
}

fn hashed([x, y]: [f64; 2], salt: u64) -> f64 {
    let mut state = (x as i64 as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((y as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add(salt);
    state ^= state >> 30;
    state = state.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    state ^= state >> 31;
    (state >> 11) as f64 / (1_u64 << 53) as f64
}

fn noise(x: f64, y: f64) -> f64 {
    let (left, bottom) = (x.floor(), y.floor());
    let smooth = |t: f64| t * t * (3.0 - 2.0 * t);
    let (u, v) = (smooth(x - left), smooth(y - bottom));
    let at = |right: f64, up: f64| hashed([left + right, bottom + up], 0);
    let low = at(0.0, 0.0) + (at(1.0, 0.0) - at(0.0, 0.0)) * u;
    let high = at(0.0, 1.0) + (at(1.0, 1.0) - at(0.0, 1.0)) * u;
    low + (high - low) * v
}
