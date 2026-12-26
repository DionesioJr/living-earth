mod arms;
mod centre;

use glam::DVec2;

use super::Rose;
use super::builder::{Builder, Color, PLAIN, Point, TILED, WORN};
use super::floors::MARCO_ZERO_LIFT_M;
use super::mesh::Site;

pub const UP_BEARING_DEG: f64 = 302.0;
const LIFT_M: f64 = MARCO_ZERO_LIFT_M + 0.012;
const PLANE_SAMPLES: i32 = 6;
const BORDER_SHARE: f64 = 1.012;
const STEP_M: f64 = 0.006;
const LONGEST_M: f64 = 2.0;
const SIDES: usize = 144;

const STAR_SHARE: f64 = 0.4465;
const WHITE_SHARE: f64 = 0.494;
const BLUE_INNER_SHARE: f64 = 0.692;
const BLUE_OUTER_SHARE: f64 = 0.735;
const CENTRE_SHARE: f64 = 0.146;
const SQUARE_HALF_SHARE: f64 = 0.4915;
const DISC_REACH_SHARE: f64 = 0.59;
const DISC_SHARE: f64 = 0.057;
const LINE_HALF_SHARE: f64 = 0.0015;

const GRANITE: Color = [0.47, 0.43, 0.33];
const BLUE: Color = [0.19, 0.36, 0.56];
const SALMON: Color = [0.57, 0.34, 0.23];
const WHITE: Color = [0.72, 0.70, 0.64];
const DARK_ROSE: Color = [0.30, 0.115, 0.13];
const PALE_ROSE: Color = [0.50, 0.29, 0.27];
const TURQUOISE: Color = [0.20, 0.48, 0.38];
const SAGE: Color = [0.35, 0.47, 0.35];
const OCHRE: Color = [0.60, 0.34, 0.065];
const BRIGHT_BLUE: Color = [0.11, 0.39, 0.68];
const MEDIUM_BLUE: Color = [0.11, 0.24, 0.43];
const LINE: Color = [0.045, 0.028, 0.025];

const WAVE: [(f64, f64); 9] = [
    (0.0, 0.325),
    (5.0, 0.305),
    (10.0, 0.296),
    (16.0, 0.298),
    (22.0, 0.317),
    (27.0, 0.343),
    (32.0, 0.368),
    (38.0, 0.395),
    (45.0, 0.432),
];

#[derive(Clone, Copy, Debug)]
pub enum Tint {
    Ochre,
    BrightBlue,
    MediumBlue,
    DarkRose,
}

impl Tint {
    fn color(self) -> Color {
        match self {
            Self::Ochre => OCHRE,
            Self::BrightBlue => BRIGHT_BLUE,
            Self::MediumBlue => MEDIUM_BLUE,
            Self::DarkRose => DARK_ROSE,
        }
    }
}

struct Plane {
    centre: DVec2,
    height_m: f64,
    slope: DVec2,
}

impl Plane {
    fn fitted(site: &Site, centre: DVec2, radius_m: f64) -> Self {
        let step = radius_m / f64::from(PLANE_SAMPLES);
        let offsets = (-PLANE_SAMPLES..=PLANE_SAMPLES).flat_map(|x| {
            (-PLANE_SAMPLES..=PLANE_SAMPLES)
                .map(move |y| DVec2::new(f64::from(x), f64::from(y)) * step)
        });
        let [mut count, mut total] = [0.0, 0.0];
        let [mut moment, mut spread] = [DVec2::ZERO, DVec2::ZERO];
        for offset in offsets.filter(|offset| offset.length() <= radius_m) {
            let ground = site.ground(centre + offset);
            count += 1.0;
            total += ground;
            moment += offset * ground;
            spread += offset * offset;
        }
        let mut plane = Self {
            centre,
            height_m: total / count,
            slope: moment / spread,
        };
        let rim = circle(BORDER_SHARE)
            .into_iter()
            .map(|at| centre + at * radius_m);
        plane.height_m += rim
            .map(|at| site.ground(at) - plane.point(at, 0.0).ground)
            .fold(0.0, f64::max);
        plane
    }

    fn point(&self, at: DVec2, above: f64) -> Point {
        Point::new(at, self.height_m + self.slope.dot(at - self.centre), above)
    }
}

struct Painter<'a> {
    builder: &'a mut Builder,
    plane: Plane,
    centre: DVec2,
    radius_m: f64,
    right: DVec2,
    up: DVec2,
}

fn heading(bearing_deg: f64) -> DVec2 {
    let angle = bearing_deg.to_radians();
    DVec2::new(angle.sin(), angle.cos())
}

fn polar(bearing_deg: f64, share: f64) -> DVec2 {
    heading(bearing_deg) * share
}

fn arc([from, to]: [f64; 2], share: f64) -> impl Iterator<Item = DVec2> {
    let pieces = ((to - from).abs() / 360.0 * SIDES as f64).ceil().max(1.0) as usize;
    (0..=pieces).map(move |index| polar(from + (to - from) * index as f64 / pieces as f64, share))
}

fn circle(share: f64) -> Vec<DVec2> {
    let mut ring: Vec<DVec2> = arc([0.0, 360.0], share).collect();
    ring.pop();
    ring
}

fn sector(bearings: [f64; 2], [outer, inner]: [f64; 2]) -> Vec<DVec2> {
    arc(bearings, outer)
        .chain(arc([bearings[1], bearings[0]], inner))
        .collect()
}

impl Painter<'_> {
    fn world(&self, at: DVec2) -> DVec2 {
        self.centre + (self.right * at.x + self.up * at.y) * self.radius_m
    }

    fn cover(&mut self, rings: &[Vec<DVec2>], layer: u8, color: Color, material: u8) {
        let lift = LIFT_M + f64::from(layer) * STEP_M;
        let world: Vec<Vec<DVec2>> = rings
            .iter()
            .map(|ring| ring.iter().map(|at| self.world(*at)).collect())
            .collect();
        let (plane, centre, right, up) = (&self.plane, self.centre, self.right, self.up);
        let uv = move |at: DVec2| DVec2::new((at - centre).dot(right), (at - centre).dot(up));
        self.builder.flat_mapped(
            &world,
            LONGEST_M,
            &|at| plane.point(at, lift),
            &uv,
            color,
            material,
        );
    }

    fn fill(&mut self, outline: Vec<DVec2>, layer: u8, color: Color) {
        self.cover(&[outline], layer, color, WORN);
    }

    fn band(&mut self, [outer, inner]: [f64; 2], layer: u8, color: Color, material: u8) {
        self.cover(&[circle(outer), circle(inner)], layer, color, material);
    }

    fn stroke(&mut self, [from, to]: [DVec2; 2], half: f64, layer: u8, color: Color) {
        let across = (to - from).normalize_or_zero().perp() * half;
        let outline = vec![from + across, to + across, to - across, from - across];
        self.cover(&[outline], layer, color, PLAIN);
    }

    fn rings(&mut self) {
        self.band([BORDER_SHARE, 1.0], 0, DARK_ROSE, WORN);
        let rim: Vec<DVec2> = circle(BORDER_SHARE)
            .into_iter()
            .map(|at| self.world(at))
            .collect();
        let plane = &self.plane;
        self.builder.skirt(
            &rim,
            LONGEST_M,
            &|at| plane.point(at, LIFT_M),
            LIFT_M,
            DARK_ROSE,
            WORN,
        );
        self.band([1.0, BLUE_OUTER_SHARE], 0, GRANITE, TILED);
        self.band([BLUE_OUTER_SHARE, BLUE_INNER_SHARE], 0, BLUE, WORN);
        self.band([BLUE_INNER_SHARE, WHITE_SHARE], 0, SALMON, WORN);
        self.band([WHITE_SHARE, STAR_SHARE], 0, WHITE, WORN);
        self.fill(circle(STAR_SHARE), 0, PALE_ROSE);
        for index in 0..32 {
            let bearing = 11.25 * f64::from(index) + 5.6;
            let seam = |[outer, inner]: [f64; 2]| [polar(bearing, inner), polar(bearing, outer)];
            self.stroke(
                seam([BLUE_INNER_SHARE, WHITE_SHARE]),
                0.0006,
                1,
                [0.40, 0.23, 0.16],
            );
            self.stroke(
                seam([BLUE_OUTER_SHARE, BLUE_INNER_SHARE]),
                0.0006,
                1,
                [0.12, 0.24, 0.40],
            );
        }
    }

    fn sectors(&mut self) {
        for quarter in 0..4 {
            let start = 45.0 + 90.0 * f64::from(quarter);
            self.fill(
                sector([start, start + 45.0], [STAR_SHARE, CENTRE_SHARE]),
                1,
                TURQUOISE,
            );
            let wave = WAVE
                .iter()
                .rev()
                .map(|(turn, share)| polar(start + turn, *share));
            let outer = arc([start, start + 45.0], STAR_SHARE).chain(wave).collect();
            self.fill(outer, 2, SAGE);
        }
    }

    fn arms(&mut self) {
        for pieces in arms::ARMS {
            for (index, (tint, points)) in pieces.iter().enumerate() {
                let outline = points.iter().map(|at| DVec2::from_array(*at)).collect();
                self.fill(outline, 2 + u8::from(index % 2 == 1), tint.color());
            }
        }
    }

    fn figure(&mut self) {
        let t = SQUARE_HALF_SHARE;
        let tip = t * std::f64::consts::SQRT_2;
        let corner = WHITE_SHARE * std::f64::consts::FRAC_1_SQRT_2;
        for quarter in 0..4 {
            let turn = DVec2::from_angle(-std::f64::consts::FRAC_PI_2 * f64::from(quarter));
            let turned = |x: f64, y: f64| turn.rotate(DVec2::new(x, y));
            for ends in [
                [turned(0.0, t), turned(t, t)],
                [turned(0.0, tip), turned(0.0, WHITE_SHARE)],
                [turned(0.0, tip), turned(-tip / 2.0, tip / 2.0)],
                [turned(t, t), turned(corner, corner)],
            ] {
                self.stroke(ends, LINE_HALF_SHARE, 4, LINE);
            }
        }
        for quarter in 0..4 {
            let at = polar(45.0 + 90.0 * f64::from(quarter), DISC_REACH_SHARE);
            let disc = circle(DISC_SHARE)
                .iter()
                .map(|offset| at + *offset)
                .collect();
            self.fill(disc, 5, [0.27, 0.46, 0.34]);
            for arm in [DVec2::X, DVec2::Y] {
                self.stroke(
                    [at - arm * 0.007, at + arm * 0.007],
                    0.0012,
                    6,
                    [0.07, 0.10, 0.06],
                );
            }
        }
    }
}

pub fn paint(builder: &mut Builder, site: &Site, roses: &[Rose]) {
    for rose in roses {
        let centre = site.flatten(&[rose.center])[0];
        let mut painter = Painter {
            builder: &mut *builder,
            plane: Plane::fitted(site, centre, rose.radius_m),
            centre,
            radius_m: rose.radius_m,
            right: heading(UP_BEARING_DEG + 90.0),
            up: heading(UP_BEARING_DEG),
        };
        painter.rings();
        painter.sectors();
        painter.arms();
        painter.figure();
        painter.centre_stone();
        painter.lettering();
    }
}

#[cfg(test)]
mod tests;
