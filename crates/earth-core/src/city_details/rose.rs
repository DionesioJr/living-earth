use std::f64::consts::TAU;

use glam::DVec2;

use super::Rose;
use super::builder::{Builder, Color, PLAIN, ring};
use super::floors::MARCO_ZERO_LIFT_M;
use super::mesh::Site;

const LIFT_M: f64 = MARCO_ZERO_LIFT_M + 0.005;
const STEP_M: f64 = 0.015;
const LONGEST_M: f64 = 2.0;
const SIDES: usize = 72;
const WEDGE_BEARING_DEG: f64 = 297.0;
const CONCRETE_PALE: Color = [0.44, 0.40, 0.31];
const BLUE: Color = [0.23, 0.37, 0.55];
const PINK: Color = [0.55, 0.34, 0.24];
const WHITE: Color = [0.70, 0.68, 0.60];
const GREEN_PALE: Color = [0.26, 0.44, 0.33];
const BRICK_RED: Color = [0.23, 0.085, 0.08];
const OCHRE: Color = [0.57, 0.32, 0.07];
const SKY_BLUE: Color = [0.18, 0.33, 0.55];
const LINE: Color = [0.20, 0.11, 0.09];
const BRASS: Color = [0.28, 0.18, 0.04];

struct Painter<'a> {
    builder: &'a mut Builder,
    site: &'a Site<'a>,
    centre: DVec2,
    radius_m: f64,
    layer: f64,
}

impl Painter<'_> {
    fn toward(&self, bearing_deg: f64, share: f64) -> DVec2 {
        let angle = bearing_deg.to_radians();
        self.centre + DVec2::new(angle.sin(), angle.cos()) * (self.radius_m * share)
    }

    fn cover(&mut self, rings: &[Vec<DVec2>], color: Color) {
        let lift = LIFT_M + self.layer * STEP_M;
        let site = self.site;
        self.builder
            .flat(rings, LONGEST_M, &|at| site.point(at, lift), color, PLAIN);
    }

    fn fill(&mut self, outline: Vec<DVec2>, color: Color) {
        self.cover(&[outline], color);
    }

    fn band(&mut self, [outer, inner]: [f64; 2], color: Color) {
        let circle = |share: f64| ring(self.centre, self.radius_m * share, SIDES);
        self.cover(&[circle(outer), circle(inner)], color);
    }

    fn disc(&mut self, centre: DVec2, share: f64, color: Color) {
        self.fill(ring(centre, self.radius_m * share, SIDES), color);
        self.layer += 1.0;
    }

    fn line(&mut self, [from, to]: [DVec2; 2]) {
        let across = (to - from).normalize_or_zero().perp() * (self.radius_m * 0.004);
        self.fill(
            vec![from + across, to + across, to - across, from - across],
            LINE,
        );
    }

    fn star_point(&mut self, bearing: f64) {
        let shape = |points: &[(f64, f64)], painter: &Self| -> Vec<DVec2> {
            points
                .iter()
                .map(|(turn, share)| painter.toward(bearing + turn, *share))
                .collect()
        };
        let base = shape(
            &[
                (-30.0, 0.14),
                (-24.0, 0.44),
                (0.0, 0.445),
                (24.0, 0.44),
                (30.0, 0.14),
            ],
            self,
        );
        self.fill(base, BRICK_RED);
        self.layer += 1.0;
        for (points, color) in [
            ([(-28.0, 0.145), (-17.0, 0.40), (-2.0, 0.22)], OCHRE),
            ([(2.0, 0.20), (6.0, 0.41), (20.0, 0.33)], OCHRE),
            ([(-14.0, 0.29), (2.0, 0.40), (-3.0, 0.27)], SKY_BLUE),
            ([(12.0, 0.22), (22.0, 0.42), (26.0, 0.24)], SKY_BLUE),
        ] {
            let triangle = shape(&points, self);
            self.fill(triangle, color);
        }
        self.layer += 1.0;
    }

    fn rose(&mut self) {
        let centre = self.centre;
        for (limits, color) in [
            ([1.0, 0.735], CONCRETE_PALE),
            ([0.735, 0.68], BLUE),
            ([0.68, 0.49], PINK),
            ([0.49, 0.445], WHITE),
        ] {
            self.band(limits, color);
        }
        self.fill(ring(centre, self.radius_m * 0.445, SIDES), GREEN_PALE);
        self.layer += 1.0;
        let corners = [45.0, 135.0, 225.0, 315.0].map(|bearing| self.toward(bearing, 0.68));
        for index in 0..4 {
            self.line([corners[index], corners[(index + 1) % 4]]);
            let cardinal = self.toward(90.0 * index as f64, 0.60);
            self.line([corners[index], cardinal]);
            self.line([corners[(index + 3) % 4], cardinal]);
        }
        self.layer += 1.0;
        for index in 0..4 {
            let cardinal = self.toward(90.0 * f64::from(index), 0.60);
            self.fill(ring(cardinal, self.radius_m * 0.055, 24), GREEN_PALE);
        }
        self.layer += 1.0;
        let first = WEDGE_BEARING_DEG.to_radians().rem_euclid(TAU).to_degrees();
        for index in 0..4 {
            self.star_point(first + 45.0 + 90.0 * f64::from(index));
        }
        for index in 0..4 {
            let bearing = first + 90.0 * f64::from(index);
            let wedge = vec![
                self.toward(bearing - 28.0, 0.14),
                self.toward(bearing - 20.5, 0.445),
                self.toward(bearing, 0.447),
                self.toward(bearing + 20.5, 0.445),
                self.toward(bearing + 28.0, 0.14),
            ];
            self.fill(wedge, GREEN_PALE);
        }
        self.layer += 1.0;
        self.disc(centre, 0.145, BRICK_RED);
        self.disc(centre, 0.098, WHITE);
        self.disc(centre, 0.025, BRASS);
    }
}

pub fn paint<'a>(builder: &'a mut Builder, site: &'a Site<'a>, roses: &[Rose]) {
    let mut painter = Painter {
        builder,
        site,
        centre: DVec2::ZERO,
        radius_m: 0.0,
        layer: 0.0,
    };
    for rose in roses {
        painter.centre = site.flatten(&[rose.center])[0];
        painter.radius_m = rose.radius_m;
        painter.layer = 0.0;
        painter.rose();
    }
}
