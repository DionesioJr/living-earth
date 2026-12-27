use glam::{DVec2, DVec3};

use super::super::Facade;
use super::super::StyleBook;
use super::super::notes::{DomeShape, Tower};
use super::super::runs::{Run, runs};
use super::ornaments::{Stand, facing};
use super::{Look, MeshBuilder, decimetres};

const PROUD_M: f64 = 0.45;
const PINNACLE_HALF_M: f64 = 0.2;
const PINNACLE_M: f64 = 1.5;

impl MeshBuilder {
    pub(super) fn add_tower(
        &mut self,
        fronts: &[Run],
        tower: &Tower,
        styles: &StyleBook,
        [bottom, ground]: [f64; 2],
        look: Look,
    ) {
        let Some(front) = facing(fronts, tower.toward) else {
            return;
        };
        let half = tower.width_m / 2.0;
        let extent = |axis: DVec2| {
            fronts
                .iter()
                .flat_map(|run| &run.edges)
                .map(|edge| edge.start.dot(axis))
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], at| {
                    [low.min(at), high.max(at)]
                })
        };
        let [left, right] = extent(front.along);
        let [_, ahead] = extent(front.out);
        let stand = Stand {
            origin: front.along * (f64::midpoint(left, right) + tower.offset_m) + front.out * ahead,
            ..front
        };
        let ring = [
            (-half, PROUD_M),
            (-half, PROUD_M - tower.width_m),
            (half, PROUD_M - tower.width_m),
            (half, PROUD_M),
        ]
        .map(|(along, out)| stand.point(along, out, 0.0).truncate());
        let ring = counterclockwise(ring);
        let style = styles.get(tower.style);
        let top = ground + tower.height_m;
        let walls = Look {
            facade: Facade {
                height_dm: decimetres(tower.height_m),
                ..look.facade
            },
            ..look.painted(style.wall)
        };
        for run in runs(&ring) {
            self.add_run(&run, [bottom, top], tower.style, walls);
        }
        self.add_cornices(&ring, style, [ground, top], walls);
        let trim = walls.painted(style.trim);
        let lid = ring.map(|point| point.extend(top));
        self.add_flat(&lid, lid[0] - DVec3::Z, DVec3::Z, trim);
        let pinnacle = half - PINNACLE_HALF_M;
        for [along, out] in [[-1.0, -1.0], [-1.0, 1.0], [1.0, -1.0], [1.0, 1.0]] {
            let u = along * pinnacle;
            let n = PROUD_M - half + out * pinnacle;
            let size = [u - PINNACLE_HALF_M, u + PINNACLE_HALF_M];
            let depth = [n - PINNACLE_HALF_M, n + PINNACLE_HALF_M];
            self.add_box(stand, size, depth, [top, top + PINNACLE_M * 0.6], trim);
            let tip = [u - PINNACLE_HALF_M / 2.0, u + PINNACLE_HALF_M / 2.0];
            let narrow = [n - PINNACLE_HALF_M / 2.0, n + PINNACLE_HALF_M / 2.0];
            self.add_box(
                stand,
                tip,
                narrow,
                [top + PINNACLE_M * 0.6, top + PINNACLE_M],
                trim,
            );
        }
        let slender = match tower.dome.shape {
            DomeShape::Round => 1.0,
            DomeShape::Pointed => 1.55,
            DomeShape::Bell => 1.25,
        };
        let crest = top + tower.dome.radius_m * slender;
        let centre = stand.point(0.0, PROUD_M - half, 0.0).truncate();
        self.add_dome(centre, &tower.dome, true, [top, crest + 0.4], look);
    }
}

fn counterclockwise(mut ring: [DVec2; 4]) -> [DVec2; 4] {
    let twice: f64 = (0..ring.len())
        .map(|index| ring[index].perp_dot(ring[(index + 1) % ring.len()]))
        .sum();
    if twice < 0.0 {
        ring.reverse();
    }
    ring
}
