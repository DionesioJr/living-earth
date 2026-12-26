use glam::DVec2;
use serde::Deserialize;

use super::super::builder::{BRONZE, Color, WORN};
use super::{CENTRE_SHARE, DARK_ROSE, LINE, Painter, arc, circle, polar, sector};

const LETTERING: &str = include_str!("../rose_lettering.json");
const LETTERING_UNIT: f64 = 100_000.0;
const STONE_SHARE: f64 = 0.099;
const PLATE_SHARE: f64 = 0.027;
const STONE: Color = [0.68, 0.64, 0.56];
const GROOVE: Color = [0.27, 0.23, 0.19];
const PATINA: Color = [0.075, 0.052, 0.016];
const BRASS: Color = [0.36, 0.25, 0.055];
const NAME_INK: Color = [0.02, 0.018, 0.02];

pub(super) type Shape = Vec<Vec<[f64; 2]>>;

#[derive(Deserialize)]
pub(super) struct Lettering {
    pub(super) names: Vec<Shape>,
    pub(super) plate: Vec<Shape>,
}

pub(super) fn outlines(shape: &Shape) -> Vec<Vec<DVec2>> {
    shape
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|at| DVec2::from_array(*at) / LETTERING_UNIT)
                .collect()
        })
        .collect()
}

pub(super) fn lettering() -> Option<Lettering> {
    serde_json::from_str(LETTERING).ok()
}

fn plate_ring(share: f64) -> Vec<DVec2> {
    circle(PLATE_SHARE * share)
}

impl Painter<'_> {
    pub(super) fn centre_stone(&mut self) {
        self.fill(circle(CENTRE_SHARE), 5, DARK_ROSE);
        self.fill(circle(STONE_SHARE), 6, STONE);
        self.engraving();
        self.plate();
    }

    fn groove(&mut self, ends: [DVec2; 2]) {
        self.stroke(ends, 0.00055, 7, GROOVE);
    }

    fn engraving(&mut self) {
        for quarter in 0..4 {
            let bearing = 90.0 * f64::from(quarter);
            for side in [-0.006, 0.006] {
                let shift = polar(bearing + 90.0, side);
                self.groove([polar(bearing, 0.034) + shift, polar(bearing, 0.088) + shift]);
            }
            self.groove([polar(bearing + 45.0, 0.036), polar(bearing + 45.0, 0.090)]);
        }
        for side in [90.0, 270.0] {
            for (reach, spread) in [(0.084, 36.0), (0.072, 30.0), (0.052, 24.0)] {
                let arc: Vec<DVec2> = arc([side - spread, side + spread], reach).collect();
                for pair in arc.windows(2) {
                    self.groove([pair[0], pair[1]]);
                }
            }
        }
        for side in [0.0, 180.0] {
            for tick in -7..=7 {
                let bearing = side + 5.5 * f64::from(tick);
                self.groove([polar(bearing, 0.088), polar(bearing, STONE_SHARE)]);
            }
        }
        self.band([0.0335, 0.0322], 7, GROOVE, WORN);
    }

    fn raised(&mut self, rings: &[Vec<DVec2>], layer: u8) {
        self.cover(rings, layer, BRASS, BRONZE);
    }

    fn plate(&mut self) {
        self.cover(&[circle(PLATE_SHARE * 1.09)], 8, [0.16, 0.14, 0.12], WORN);
        self.cover(&[plate_ring(1.0)], 9, PATINA, BRONZE);
        for [outer, inner] in [[1.0, 0.955], [0.815, 0.785], [0.50, 0.465]] {
            self.raised(&[plate_ring(outer), plate_ring(inner)], 10);
        }
        for bearings in [[41.0, 141.0], [219.0, 319.0]] {
            let band = sector(bearings, [PLATE_SHARE * 0.695, PLATE_SHARE * 0.625]);
            self.raised(&[band], 10);
        }
        self.segments();
        let button = plate_ring(0.11);
        self.raised(&[button], 10);
        for arm in [DVec2::X, DVec2::Y] {
            let reach = arm * PLATE_SHARE * 0.07;
            self.stroke([-reach, reach], PLATE_SHARE * 0.012, 11, LINE);
        }
        let dot = plate_ring(0.03)
            .iter()
            .map(|at| *at + polar(180.0, PLATE_SHARE * 0.885))
            .collect();
        self.raised(&[dot], 10);
    }

    fn segments(&mut self) {
        let [reach, gap] = [0.44_f64, 0.135_f64];
        let open = (gap / reach).asin().to_degrees();
        for quarter in 0..4 {
            let start = 90.0 * f64::from(quarter);
            let inner = polar(start + 45.0, PLATE_SHARE * gap * std::f64::consts::SQRT_2);
            let mut outline: Vec<DVec2> =
                arc([start + open, start + 90.0 - open], PLATE_SHARE * reach).collect();
            outline.push(inner);
            self.raised(&[outline], 10);
        }
    }

    pub(super) fn lettering(&mut self) {
        let Some(lettering) = lettering() else {
            return;
        };
        for shape in &lettering.names {
            self.cover(&outlines(shape), 2, NAME_INK, WORN);
        }
        for shape in &lettering.plate {
            self.raised(&outlines(shape), 11);
        }
    }
}
