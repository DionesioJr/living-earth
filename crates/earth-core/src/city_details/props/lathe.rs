use std::f64::consts::TAU;

use glam::{DVec2, DVec3};

use super::super::builder::{Builder, Color};
use super::at;

pub(super) fn turned(
    builder: &mut Builder,
    centre: DVec2,
    profile: &[[f64; 2]],
    sides: usize,
    color: Color,
    material: u8,
) {
    let point = |side: usize, [radius, height]: [f64; 2]| {
        let angle = TAU * side as f64 / sides as f64;
        let spot = centre + DVec2::from_angle(angle) * radius;
        at(spot.x, spot.y, height)
    };
    for pair in profile.windows(2) {
        for side in 0..sides {
            builder.quad(
                [
                    point(side, pair[0]),
                    point(side + 1, pair[0]),
                    point(side + 1, pair[1]),
                    point(side, pair[1]),
                ],
                color,
                material,
            );
        }
    }
}

pub(super) fn ball(
    builder: &mut Builder,
    [x, y, z]: [f64; 3],
    radius: f64,
    sides: usize,
    color: Color,
    material: u8,
) {
    let profile: Vec<[f64; 2]> = (0..=sides / 2)
        .map(|step| {
            let turn = TAU / 2.0 * step as f64 / (sides / 2) as f64;
            [radius * turn.sin(), z - radius * turn.cos()]
        })
        .collect();
    turned(builder, DVec2::new(x, y), &profile, sides, color, material);
}

pub(super) fn tube(
    builder: &mut Builder,
    [from, to]: [[f64; 3]; 2],
    [start, end]: [f64; 2],
    sides: usize,
    color: Color,
    material: u8,
) {
    let [from, to] = [from, to].map(DVec3::from_array);
    let Some(axis) = (to - from).try_normalize() else {
        return;
    };
    let side = axis.any_orthonormal_vector();
    let other = axis.cross(side);
    let point = |index: usize, centre: DVec3, radius: f64| {
        let angle = TAU * index as f64 / sides as f64;
        let spot = centre + (side * angle.cos() + other * angle.sin()) * radius;
        at(spot.x, spot.y, spot.z)
    };
    for index in 0..sides {
        builder.quad(
            [
                point(index, from, start),
                point(index + 1, from, start),
                point(index + 1, to, end),
                point(index, to, end),
            ],
            color,
            material,
        );
        for (centre, radius) in [(from, start), (to, end)] {
            builder.triangle(
                [
                    at(centre.x, centre.y, centre.z),
                    point(index, centre, radius),
                    point(index + 1, centre, radius),
                ],
                color,
                material,
            );
        }
    }
}
