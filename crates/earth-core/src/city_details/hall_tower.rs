use glam::DVec2;

use super::Hall;
use super::builder::{Builder, Color, PLAIN, Point, REFLECT_GLASS, WALL_PANEL, WORN};
use super::hall::face;
use super::mesh::Site;

const CROWN: Color = [0.34, 0.33, 0.30];
const CROWN_SHADE: Color = [0.07, 0.07, 0.068];
const CORE: Color = [0.075, 0.068, 0.060];
const CORE_EDGE: Color = [0.20, 0.19, 0.17];
const SLIT: Color = [0.05, 0.07, 0.085];

const ARC_DEGREES: [f64; 2] = [-55.0, 115.0];
const ARC_STEPS: u32 = 24;
const OVERHANG_M: f64 = 1.1;
const CROWN_WIDTH_M: f64 = 2.6;
const CROWN_HEIGHT_M: f64 = 1.1;
const CORE_PROUD_M: f64 = 0.5;
const CORE_ABOVE_M: f64 = 2.2;
const STOREY_M: f64 = 3.4;
const BASE_M: f64 = 6.0;

fn crown(builder: &mut Builder, centre: DVec2, radius: f64, ground: f64, top: f64) {
    let at = |step: u32, reach: f64, height: f64| {
        let [from, to] = ARC_DEGREES;
        let angle = (from + (to - from) * f64::from(step) / f64::from(ARC_STEPS)).to_radians();
        Point::new(centre + DVec2::from_angle(angle) * reach, ground, height)
    };
    let outer = radius + OVERHANG_M;
    let inner = outer - CROWN_WIDTH_M;
    let [low, high] = [top, top + CROWN_HEIGHT_M];
    for step in 0..ARC_STEPS {
        let next = step + 1;
        builder.quad(
            [
                at(step, outer, low),
                at(next, outer, low),
                at(next, outer, high),
                at(step, outer, high),
            ],
            CROWN,
            WALL_PANEL,
        );
        builder.quad(
            [
                at(step, outer, high),
                at(next, outer, high),
                at(next, inner, high),
                at(step, inner, high),
            ],
            CROWN,
            WORN,
        );
        builder.quad(
            [
                at(step, inner, low),
                at(next, inner, low),
                at(next, outer, low),
                at(step, outer, low),
            ],
            CROWN_SHADE,
            PLAIN,
        );
        builder.quad(
            [
                at(next, inner, low),
                at(step, inner, low),
                at(step, inner, high),
                at(next, inner, high),
            ],
            CROWN,
            WORN,
        );
    }
}

pub(super) fn build(builder: &mut Builder, site: &Site, hall: &Hall) {
    let flat = site.flatten(&hall.corners);
    let [centre, rim, first, second] = [flat[0], flat[1], flat[2], flat[3]];
    let ground = site.ground(centre);
    let radius = centre.distance(rim);
    crown(builder, centre, radius, ground, hall.eaves_m - 0.3);
    let out = (second - first).normalize_or_zero().perp();
    let out = if out.dot((first + second) / 2.0 - centre) < 0.0 {
        -out
    } else {
        out
    };
    let [first, second] = [first, second].map(|end| end + out * CORE_PROUD_M);
    let [left, right] = if (second - first).perp().dot(out) < 0.0 {
        [first, second]
    } else {
        [second, first]
    };
    let width = left.distance(right);
    let height = hall.eaves_m + CORE_ABOVE_M;
    let mut front = face(builder, [left, right], ground);
    front.sheet(
        &[[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]],
        0.0,
        CORE,
        WALL_PANEL,
    );
    for u in [0.3, width - 0.3] {
        front.rod([u, 0.0], [u, height], 0.14, 0.08, CORE_EDGE);
    }
    front.slab([0.0, width], [height - 0.35, height], 0.18, CORE_EDGE);
    let storeys = ((hall.eaves_m - BASE_M) / STOREY_M) as usize;
    for storey in 0..storeys {
        let base = BASE_M + STOREY_M * storey as f64 + 1.0;
        for share in [0.33, 0.67] {
            let u = width * share;
            front.sheet(
                &[
                    [u - 0.25, base],
                    [u + 0.25, base],
                    [u + 0.25, base + 1.5],
                    [u - 0.25, base + 1.5],
                ],
                0.03,
                SLIT,
                REFLECT_GLASS,
            );
        }
    }
    for end in [left, right] {
        let side = [
            Point::new(end, ground, 0.0),
            Point::new(end - out * 2.5, ground, 0.0),
            Point::new(end - out * 2.5, ground, height),
            Point::new(end, ground, height),
        ];
        builder.quad(side, CORE, WALL_PANEL);
    }
    builder.quad(
        [
            Point::new(left, ground, height),
            Point::new(right, ground, height),
            Point::new(right - out * 2.5, ground, height),
            Point::new(left - out * 2.5, ground, height),
        ],
        CORE_EDGE,
        WORN,
    );
}
