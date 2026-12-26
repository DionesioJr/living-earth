use glam::{DVec2, DVec3};

use super::super::SurfaceColor;
use super::super::notes::{Dome, DomeShape};
use super::{Look, MeshBuilder};

const SIDES: u32 = 16;
const COLUMNS: u32 = 8;
const RIB_SHADE: u32 = 86;
const HEURISTIC_HEIGHT: f64 = 1.3;
const HEURISTIC_SHARE: f64 = 0.95;
const SPIKE_M: f64 = 0.09;
const DRUM_SHARE: f64 = 0.94;

fn profile(shape: DomeShape) -> (f64, &'static [[f64; 2]]) {
    match shape {
        DomeShape::Round => (
            1.0,
            &[
                [1.0, 0.0],
                [0.97, 0.26],
                [0.87, 0.5],
                [0.71, 0.71],
                [0.5, 0.87],
                [0.26, 0.97],
                [0.0, 1.0],
            ],
        ),
        DomeShape::Pointed => (
            1.55,
            &[
                [1.0, 0.0],
                [1.02, 0.14],
                [0.95, 0.38],
                [0.8, 0.6],
                [0.56, 0.79],
                [0.28, 0.91],
                [0.12, 1.0],
            ],
        ),
        DomeShape::Bell => (
            1.25,
            &[
                [1.0, 0.0],
                [0.96, 0.3],
                [0.82, 0.55],
                [0.55, 0.72],
                [0.3, 0.8],
                [0.2, 0.9],
                [0.06, 1.0],
            ],
        ),
    }
}

fn shaded(SurfaceColor(channels): SurfaceColor, percent: u32) -> SurfaceColor {
    SurfaceColor(channels.map(|channel| (u32::from(channel) * percent / 100).min(255) as u8))
}

fn direction(side: u32) -> DVec2 {
    DVec2::from_angle(f64::from(side) / f64::from(SIDES) * std::f64::consts::TAU)
}

impl MeshBuilder {
    fn add_band(
        &mut self,
        centre: DVec2,
        [low, high]: [f64; 2],
        [floor, ceiling]: [f64; 2],
        color: SurfaceColor,
        shades: [u32; 2],
        look: Look,
    ) {
        let inside = centre.extend((floor + ceiling) / 2.0 - 1.0);
        for side in 0..SIDES {
            let [from, to] = [direction(side), direction(side + 1)];
            let face = [
                (centre + from * low).extend(floor),
                (centre + to * low).extend(floor),
                (centre + to * high).extend(ceiling),
                (centre + from * high).extend(ceiling),
            ];
            let shade = shades[(side % 2) as usize];
            let outward = ((from + to) / 2.0).extend((low - high) / (ceiling - floor).max(0.05));
            self.add_flat(
                &face,
                inside,
                outward.normalize_or_zero(),
                look.painted(shaded(color, shade)),
            );
        }
    }

    pub(super) fn add_dome(
        &mut self,
        centre: DVec2,
        dome: &Dome,
        has_ornaments: bool,
        [from, top]: [f64; 2],
        look: Look,
    ) {
        let radius = dome.radius_m;
        let (slender, points) = profile(dome.shape);
        let rise = (radius * slender).min((top - from) * 0.8);
        let base = top - rise;
        if !has_ornaments {
            self.add_plain_dome(centre, dome, [from, base, top], look);
            return;
        }
        if dome.is_open {
            for column in 0..COLUMNS {
                let out = direction(column * SIDES / COLUMNS);
                let stand = super::ornaments::Stand {
                    origin: centre + out * radius * 0.86,
                    along: out.perp(),
                    out,
                };
                self.add_box(
                    stand,
                    [-0.14, 0.14],
                    [-0.14, 0.14],
                    [from, base],
                    look.painted(dome.drum),
                );
            }
            self.add_band(
                centre,
                [radius * 0.45; 2],
                [from, base],
                shaded(dome.drum, 45),
                [100, 100],
                look,
            );
        } else {
            self.add_band(
                centre,
                [radius * DRUM_SHARE; 2],
                [from, base],
                dome.drum,
                [100, 76],
                look,
            );
        }
        self.add_band(
            centre,
            [radius * 1.07; 2],
            [base - 0.25, base],
            dome.drum,
            [112, 112],
            look,
        );
        self.add_band(
            centre,
            [radius * 1.07, radius],
            [base, base + 0.05],
            dome.drum,
            [112, 112],
            look,
        );
        for pair in points.windows(2) {
            let [[inner, low], [outer, high]] = [pair[0], pair[1]];
            self.add_band(
                centre,
                [inner * radius, outer * radius],
                [base + low * rise, base + high * rise],
                dome.color,
                [100, RIB_SHADE],
                look,
            );
        }
        if dome.finial_m > 0.0 {
            let knob = radius * 0.14;
            self.add_band(
                centre,
                [knob * 0.5, knob],
                [top, top + knob],
                dome.color,
                [100, 100],
                look,
            );
            self.add_band(
                centre,
                [knob, 0.03],
                [top + knob, top + knob * 2.0],
                dome.color,
                [100, 100],
                look,
            );
            self.add_band(
                centre,
                [SPIKE_M, 0.02],
                [top + knob, top + dome.finial_m],
                shaded(dome.color, 70),
                [100, 100],
                look,
            );
        }
    }

    fn add_plain_dome(
        &mut self,
        centre: DVec2,
        dome: &Dome,
        [from, base, top]: [f64; 3],
        look: Look,
    ) {
        let radius = dome.radius_m * DRUM_SHARE;
        let (_, points) = profile(dome.shape);
        self.add_band(
            centre,
            [radius; 2],
            [from, base],
            dome.drum,
            [100, 76],
            look,
        );
        let last = points.len() - 1;
        for (index, pair) in points.windows(2).enumerate() {
            let [[inner, low], [outer, high]] = [pair[0], pair[1]];
            let outer = if index + 1 == last { 0.0 } else { outer };
            self.add_band(
                centre,
                [inner, outer].map(|share| share.min(1.0) * radius),
                [low, high].map(|share| base + share * (top - base)),
                dome.color,
                [100, RIB_SHADE],
                look,
            );
        }
    }

    pub(super) fn add_turret_cap(
        &mut self,
        centre: DVec2,
        radius: f64,
        base: f64,
        color: SurfaceColor,
        look: Look,
    ) {
        let rise = radius * HEURISTIC_SHARE * HEURISTIC_HEIGHT;
        let (_, points) = profile(DomeShape::Round);
        for pair in points.windows(2) {
            let [[inner, low], [outer, high]] = [pair[0], pair[1]];
            self.add_band(
                centre,
                [inner, outer].map(|share| share * radius * HEURISTIC_SHARE),
                [base + low * rise, base + high * rise],
                color,
                [100, 100],
                look,
            );
        }
    }

    pub(super) fn add_flat(&mut self, points: &[DVec3], inside: DVec3, outward: DVec3, look: Look) {
        self.add_polygon(points, inside, outward, look, [0; 4]);
    }
}
