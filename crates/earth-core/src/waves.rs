use std::f64::consts::{PI, TAU};

pub const WAVE_COUNT: usize = 8;
pub const OCEAN_SIZE: usize = 128;
pub const CASCADE_LENGTHS_M: [f64; 3] = [409.0, 97.0, 21.0];

const GRAVITY_M_S2: f64 = 9.806_65;
const PHILLIPS_ALPHA: f64 = 8.1e-3;
const PIERSON_MOSKOWITZ_BETA: f64 = 0.74;
const WIND_RATIO_19_5_M_TO_10_M: f64 = 1.026;
const BEAUFORT_CALM_BELOW_M_S: f64 = 0.3;
const SWELL: f64 = 0.2;
const BAND_EDGE_WAVES: f64 = 6.0;
const DIRECTION_BY_FREQUENCY: [usize; WAVE_COUNT] = [2, 4, 3, 5, 1, 6, 0, 7];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub toward_deg: f64,
    pub length_m: f64,
    pub height_m: f64,
    pub speed_m_s: f64,
}

pub struct OceanSpectrum {
    pub cells: Vec<[f32; 4]>,
    pub crest_compression: f64,
}

pub fn deep_water_wavelength_m(angular_frequency: f64) -> f64 {
    TAU * GRAVITY_M_S2 / angular_frequency.powi(2)
}

pub fn deep_water_phase_speed_m_s(angular_frequency: f64) -> f64 {
    GRAVITY_M_S2 / angular_frequency
}

pub fn pierson_moskowitz_significant_height_m(wind_speed_10m_m_s: f64) -> f64 {
    let wind = wind_speed_10m_m_s * WIND_RATIO_19_5_M_TO_10_M;
    2.0 * (PHILLIPS_ALPHA / PIERSON_MOSKOWITZ_BETA).sqrt() * wind.powi(2) / GRAVITY_M_S2
}

pub fn pierson_moskowitz_peak_angular_frequency(wind_speed_10m_m_s: f64) -> f64 {
    reference_angular_frequency(wind_speed_10m_m_s) * (0.8 * PIERSON_MOSKOWITZ_BETA).powf(0.25)
}

pub fn pierson_moskowitz_energy_quantile(wind_speed_10m_m_s: f64, energy_fraction: f64) -> f64 {
    reference_angular_frequency(wind_speed_10m_m_s)
        * (PIERSON_MOSKOWITZ_BETA / -energy_fraction.ln()).powf(0.25)
}

pub fn cosine_squared_spreading_quantile_deg(energy_fraction: f64) -> f64 {
    let (mut low, mut high) = (-90.0_f64, 90.0_f64);
    for _ in 0..50 {
        let middle = (low + high) / 2.0;
        let angle = middle.to_radians();
        let cumulative = 0.5 + (2.0 * angle + (2.0 * angle).sin()) / TAU;
        if cumulative < energy_fraction {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low + high) / 2.0
}

pub fn pierson_moskowitz_waves(
    wind_speed_10m_m_s: f64,
    wind_from_deg: f64,
) -> Option<[Wave; WAVE_COUNT]> {
    if wind_speed_10m_m_s < BEAUFORT_CALM_BELOW_M_S {
        return None;
    }
    let height_m = pierson_moskowitz_significant_height_m(wind_speed_10m_m_s)
        / (2.0 * WAVE_COUNT as f64).sqrt();
    let bin_center = |index: usize| (index as f64 + 0.5) / WAVE_COUNT as f64;
    Some(std::array::from_fn(|index| {
        let frequency = pierson_moskowitz_energy_quantile(wind_speed_10m_m_s, bin_center(index));
        let deviation =
            cosine_squared_spreading_quantile_deg(bin_center(DIRECTION_BY_FREQUENCY[index]));
        Wave {
            toward_deg: (wind_from_deg + 180.0 + deviation).rem_euclid(360.0),
            length_m: deep_water_wavelength_m(frequency),
            height_m,
            speed_m_s: deep_water_phase_speed_m_s(frequency),
        }
    }))
}

pub fn whitecap_fraction(wind_speed_10m_m_s: f64) -> f64 {
    (3.84e-6 * wind_speed_10m_m_s.powf(3.41)).min(0.1)
}

pub fn ocean_spectrum(wind_speed_10m_m_s: f64, wind_from_deg: f64) -> OceanSpectrum {
    let size = OCEAN_SIZE;
    let toward = (wind_from_deg + 180.0).to_radians();
    let mut cells = Vec::with_capacity(CASCADE_LENGTHS_M.len() * size * size);
    let mut compression = 0.0;
    for (cascade, length) in CASCADE_LENGTHS_M.iter().enumerate() {
        let step = TAU / length;
        let edge = |index: usize| {
            CASCADE_LENGTHS_M
                .get(index)
                .map_or(f64::INFINITY, |next| TAU * BAND_EDGE_WAVES / next)
        };
        let low = if cascade == 0 { 0.0 } else { edge(cascade) };
        let high = edge(cascade + 1);
        let amplitudes: Vec<[f64; 2]> = (0..size * size)
            .map(|index| {
                let (column, row) = (index % size, index / size);
                let east = (column as f64 - (size / 2) as f64) * step;
                let north = (row as f64 - (size / 2) as f64) * step;
                let number = east.hypot(north);
                let is_outside = column == 0 || row == 0 || number <= low || number > high;
                if is_outside || wind_speed_10m_m_s < BEAUFORT_CALM_BELOW_M_S {
                    return [0.0; 2];
                }
                let frequency = (GRAVITY_M_S2 * number).sqrt();
                let theta = (east.atan2(north) - toward + PI).rem_euclid(TAU) - PI;
                let variance = frequency_spectrum(wind_speed_10m_m_s, frequency)
                    * spreading(wind_speed_10m_m_s, frequency, theta)
                    * GRAVITY_M_S2
                    / (2.0 * frequency * number)
                    * step.powi(2);
                compression += variance * number.powi(2);
                let scale = (variance / 2.0).sqrt();
                random_phase((cascade * size * size + index) as u64).map(|value| value * scale)
            })
            .collect();
        cells.extend((0..size * size).map(|index| {
            let mirrored = (size - index / size) % size * size + (size - index % size) % size;
            let [real, imaginary] = amplitudes[index];
            let [other_real, other_imaginary] = amplitudes[mirrored];
            [real, imaginary, other_real, -other_imaginary].map(|value| value as f32)
        }));
    }
    OceanSpectrum {
        cells,
        crest_compression: compression.sqrt(),
    }
}

fn frequency_spectrum(wind_speed_10m_m_s: f64, frequency: f64) -> f64 {
    let reference = reference_angular_frequency(wind_speed_10m_m_s);
    PHILLIPS_ALPHA * GRAVITY_M_S2.powi(2) / frequency.powi(5)
        * (-PIERSON_MOSKOWITZ_BETA * (reference / frequency).powi(4)).exp()
}

fn spreading(wind_speed_10m_m_s: f64, frequency: f64, theta: f64) -> f64 {
    let ratio = frequency / pierson_moskowitz_peak_angular_frequency(wind_speed_10m_m_s);
    let power = if ratio > 1.0 {
        9.77 * ratio.powf(-2.5)
    } else {
        6.97 * ratio.powi(5)
    } + 16.0 * ratio.min(20.0).tanh() * SWELL * SWELL;
    let normalisation = if power < 5.0 {
        -0.000564 * power.powi(4) + 0.00776 * power.powi(3) - 0.044 * power.powi(2)
            + 0.192 * power
            + 0.163
    } else {
        -4.8e-8 * power.powi(4) + 1.07e-5 * power.powi(3) - 9.53e-4 * power.powi(2)
            + 5.9e-2 * power
            + 3.93e-1
    };
    normalisation * (theta / 2.0).cos().abs().powf(2.0 * power)
}

fn random_phase(seed: u64) -> [f64; 2] {
    let mut value = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    let turn = ((value ^ (value >> 31)) >> 11) as f64 / (1_u64 << 53) as f64;
    let (sin, cos) = (TAU * turn).sin_cos();
    [cos, sin]
}

fn reference_angular_frequency(wind_speed_10m_m_s: f64) -> f64 {
    GRAVITY_M_S2 / (wind_speed_10m_m_s * WIND_RATIO_19_5_M_TO_10_M)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(found: f64, expected: f64, tolerance: f64) {
        assert!(
            (found - expected).abs() < tolerance,
            "{found}, esperado {expected}"
        );
    }

    #[test]
    fn significant_height_follows_the_published_formula() {
        let published = |wind_19_5_m: f64| 0.21 * wind_19_5_m.powi(2) / GRAVITY_M_S2;
        assert_close(
            pierson_moskowitz_significant_height_m(20.0 / 1.026),
            published(20.0),
            0.05,
        );
        assert_close(pierson_moskowitz_significant_height_m(10.0), 2.246, 0.001);
        assert_eq!(pierson_moskowitz_significant_height_m(0.0), 0.0);
    }

    #[test]
    fn peak_travels_faster_than_the_wind_as_published() {
        let speed = deep_water_phase_speed_m_s(pierson_moskowitz_peak_angular_frequency(10.0));
        assert_close(speed, 1.14 * 10.26, 0.01);
        assert_close(speed / 10.0, 1.17, 0.005);
    }

    #[test]
    fn deep_water_dispersion_matches_a_ten_second_wave() {
        let frequency = TAU / 10.0;
        assert_close(deep_water_wavelength_m(frequency), 156.078, 0.001);
        assert_close(deep_water_phase_speed_m_s(frequency), 15.6078, 0.0001);
    }

    #[test]
    fn energy_quantiles_match_the_integrated_spectrum() {
        let reference = reference_angular_frequency(10.0);
        let spectrum = |frequency: f64| {
            PHILLIPS_ALPHA * GRAVITY_M_S2.powi(2) / frequency.powi(5)
                * (-PIERSON_MOSKOWITZ_BETA * (reference / frequency).powi(4)).exp()
        };
        let step = 1e-4;
        let energy_up_to = |limit: f64| {
            (0..(limit / step) as usize)
                .map(|index| spectrum((index as f64 + 0.5) * step) * step)
                .sum::<f64>()
        };
        let total = energy_up_to(60.0);
        assert_close(
            4.0 * total.sqrt(),
            pierson_moskowitz_significant_height_m(10.0),
            1e-3,
        );
        for fraction in [0.1, 0.5, 0.9] {
            let quantile = pierson_moskowitz_energy_quantile(10.0, fraction);
            assert_close(energy_up_to(quantile) / total, fraction, 1e-3);
        }
    }

    #[test]
    fn waves_carry_the_whole_spectrum_downwind() {
        let waves = pierson_moskowitz_waves(10.0, 90.0).unwrap();
        let variance: f64 = waves.iter().map(|w| (w.height_m / 2.0).powi(2) / 2.0).sum();
        assert_close(
            4.0 * variance.sqrt(),
            pierson_moskowitz_significant_height_m(10.0),
            1e-9,
        );
        let mean = waves.iter().map(|w| w.toward_deg).sum::<f64>() / WAVE_COUNT as f64;
        assert_close(mean, 270.0, 1e-9);
        assert!(waves.iter().all(|w| (w.toward_deg - 270.0).abs() < 90.0));
        assert!(
            waves
                .iter()
                .all(|w| (w.speed_m_s.powi(2) - GRAVITY_M_S2 * w.length_m / TAU).abs() < 1e-9)
        );
        assert!(
            waves
                .windows(2)
                .all(|pair| pair[0].length_m > pair[1].length_m)
        );
    }

    #[test]
    fn calm_wind_raises_no_waves() {
        assert_eq!(pierson_moskowitz_waves(0.0, 0.0), None);
        assert_eq!(pierson_moskowitz_waves(0.29, 0.0), None);
        assert!(pierson_moskowitz_waves(0.31, 0.0).is_some());
    }

    #[test]
    fn simulated_sea_has_the_height_announced_on_screen() {
        for wind in [5.0, 10.0, 15.0] {
            let spectrum = ocean_spectrum(wind, 90.0);
            let variance: f64 = spectrum
                .cells
                .iter()
                .map(|cell| cell.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>())
                .sum();
            let expected = pierson_moskowitz_significant_height_m(wind);
            assert_close(4.0 * variance.sqrt(), expected, 0.05 * expected);
        }
    }

    #[test]
    fn simulated_waves_travel_downwind() {
        let spectrum = ocean_spectrum(8.0, 90.0);
        let half = (OCEAN_SIZE / 2) as f64;
        let (mut westward, mut total) = (0.0, 0.0);
        for (index, cell) in spectrum.cells.iter().enumerate() {
            let east = (index % OCEAN_SIZE) as f64 - half;
            let north = (index / OCEAN_SIZE % OCEAN_SIZE) as f64 - half;
            let energy = f64::from(cell[0]).powi(2) + f64::from(cell[1]).powi(2);
            total += energy;
            westward -= energy * east / east.hypot(north).max(1.0);
        }
        assert!(westward / total > 0.5, "{}", westward / total);
    }

    #[test]
    fn calm_wind_leaves_the_simulated_sea_flat() {
        let spectrum = ocean_spectrum(0.29, 0.0);
        assert!(spectrum.cells.iter().all(|cell| *cell == [0.0; 4]));
        assert_eq!(spectrum.crest_compression, 0.0);
    }

    #[test]
    fn whitecaps_appear_only_with_enough_wind() {
        assert!(whitecap_fraction(3.0) < 0.0002);
        assert!(whitecap_fraction(10.0) > 0.005);
        assert_eq!(whitecap_fraction(40.0), 0.1);
    }
}
