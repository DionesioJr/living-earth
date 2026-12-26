use glam::Vec3;

use super::cockpit::SCREEN_Y;
use super::shapes::{Paint, Shape};
use crate::layers::car::material;

const SEGMENTS: [u8; 10] = [
    0b011_1111, 0b000_0110, 0b101_1011, 0b100_1111, 0b110_0110, 0b110_1101, 0b111_1101, 0b000_0111,
    0b111_1111, 0b110_1111,
];
const REVERSE: u8 = 0b101_0000;
const NEUTRAL: u8 = 0b101_0100;

fn seven(shape: &mut Shape, lit: u8, (x, z): (f32, f32), height: f32, paint: Paint) {
    let (width, half, stroke) = (height * 0.55, height / 2.0, height * 0.11);
    let y = SCREEN_Y - 0.002;
    let mut bar = |left: f32, low: f32, right: f32, high: f32| {
        let corner = |a: f32, b: f32| Vec3::new(x + a, y, z + b);
        shape.quad(
            [
                corner(left, low),
                corner(right, low),
                corner(right, high),
                corner(left, high),
            ],
            paint,
        );
    };
    let bars = [
        (0.0, height - stroke, width, height),
        (width - stroke, half, width, height),
        (width - stroke, 0.0, width, half),
        (0.0, 0.0, width, stroke),
        (0.0, 0.0, stroke, half),
        (0.0, half, stroke, height),
        (0.0, half - stroke / 2.0, width, half + stroke / 2.0),
    ];
    for (index, (left, low, right, high)) in bars.into_iter().enumerate() {
        if lit & (1 << index) != 0 {
            bar(left, low, right, high);
        }
    }
}

pub fn screen(speed_km_h: f64, gear: &str) -> Shape {
    let paint = Paint {
        color: Vec3::new(0.55, 0.9, 1.0),
        material: material::GLOW,
    };
    let mut shape = Shape::default();
    let speed = speed_km_h.round().clamp(0.0, 999.0) as u32;
    let text = speed.to_string();
    let height = 0.046;
    let advance = height * 0.75;
    let left = -0.37 - advance * text.len() as f32 / 2.0 - 0.02;
    for (place, digit) in text.bytes().enumerate() {
        let lit = SEGMENTS[usize::from(digit - b'0')];
        seven(
            &mut shape,
            lit,
            (left + advance * place as f32, 0.945),
            height,
            paint,
        );
    }
    let lit = match gear.chars().next() {
        Some('R') => REVERSE,
        Some('N') => NEUTRAL,
        Some(digit) => digit
            .to_digit(10)
            .map_or(0, |value| SEGMENTS[value as usize]),
        None => 0,
    };
    seven(&mut shape, lit, (-0.268, 0.945), 0.03, paint);
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_speed_and_gear_lights_something() {
        for speed in [0.0, 7.0, 48.4, 160.0] {
            for gear in ["N", "R", "1ª", "5ª"] {
                assert!(!screen(speed, gear).vertices.is_empty());
            }
        }
    }
}
