use glam::DVec2;

use super::Crossing;
use super::builder::{Builder, Color, PLAIN, Point, rectangle};
use super::floors::street_lift;
use super::mesh::Site;

const ASPHALT: Color = [0.115, 0.118, 0.125];
const WHITE: Color = [0.66, 0.66, 0.64];
const STRIPE_M: f64 = 0.4;
const STRIPE_PITCH_M: f64 = 0.8;
const KERB_MARGIN_M: f64 = 0.2;
const STOP_GAP_M: f64 = 1.6;
const STOP_WIDTH_M: f64 = 0.4;
const PATCH_ABOVE_M: f64 = 0.06;
const PAINT_ABOVE_M: f64 = 0.075;
const PIECE_M: f64 = 3.0;

#[derive(Clone, Copy, Debug, Default, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StopLines {
    #[default]
    None,
    Forward,
    Both,
}

pub fn paint(builder: &mut Builder, site: &Site, crossings: &[Crossing]) {
    for crossing in crossings {
        paint_one(builder, site, crossing);
    }
}

fn paint_one(builder: &mut Builder, site: &Site, crossing: &Crossing) {
    let centre = site.flatten(&[crossing.point])[0];
    let (sin, cos) = crossing.heading.to_radians().sin_cos();
    let forward = DVec2::new(sin, cos);
    let right = DVec2::new(cos, -sin);
    let lift = street_lift(crossing.order);
    let mut slab = |across: f64, along: f64, width: f64, length: f64, above: f64, color| {
        let middle = centre + right * across + forward * along;
        builder.flat(
            &[rectangle(middle, forward, width, length).to_vec()],
            PIECE_M,
            &|at| {
                let axis = centre + forward * (at - centre).dot(forward);
                Point::new(at, site.ground(axis), lift + above)
            },
            color,
            PLAIN,
        );
    };
    let [from, to] = crossing.patch_m;
    let width = crossing.width_m;
    slab(
        0.0,
        (from + to) / 2.0,
        width,
        to - from,
        PATCH_ABOVE_M,
        ASPHALT,
    );
    let usable = width - 2.0 * KERB_MARGIN_M;
    let stripes = ((usable + STRIPE_PITCH_M - STRIPE_M) / STRIPE_PITCH_M)
        .floor()
        .max(1.0) as usize;
    let first = -(stripes as f64 - 1.0) * STRIPE_PITCH_M / 2.0;
    for stripe in 0..stripes {
        let across = first + stripe as f64 * STRIPE_PITCH_M;
        slab(
            across,
            0.0,
            STRIPE_M,
            crossing.length_m,
            PAINT_ABOVE_M,
            WHITE,
        );
    }
    let back = crossing.length_m / 2.0 + STOP_GAP_M + STOP_WIDTH_M / 2.0;
    match crossing.stop {
        StopLines::None => {}
        StopLines::Forward => slab(0.0, -back, usable, STOP_WIDTH_M, PAINT_ABOVE_M, WHITE),
        StopLines::Both => {
            for side in [-1.0, 1.0] {
                slab(
                    -side * usable / 4.0,
                    side * back,
                    usable / 2.0,
                    STOP_WIDTH_M,
                    PAINT_ABOVE_M,
                    WHITE,
                );
            }
        }
    }
}
