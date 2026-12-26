use glam::DVec2;

use super::builder::{Builder, Color, PLAIN, Point, WORN};
use super::mesh::Site;
use super::{Edge, EdgeKind};

const KERB_STONE: Color = [0.50, 0.48, 0.42];
const KERB_YELLOW: Color = [0.66, 0.40, 0.02];
const RIM_STONE: Color = [0.34, 0.31, 0.25];
const PLASTER: Color = [0.56, 0.52, 0.43];
const IRON: Color = [0.022, 0.032, 0.03];
const BASE_M: f64 = 0.30;
const FENCE_FOOT_M: f64 = 0.42;
const FENCE_HEIGHT_M: f64 = 1.5;
const POST_SPACING_M: f64 = 2.4;
const BAR_SPACING_M: f64 = 0.4;

fn upright(builder: &mut Builder, foot: Point, width: f64, height: f64) {
    let ahead = foot.moved(DVec2::X * width);
    builder.beam([foot, ahead], width, height, IRON, PLAIN);
}

fn fence(builder: &mut Builder, site: &Site, [start, end]: [DVec2; 2]) {
    let length = start.distance(end);
    let along = |spacing: f64| {
        let count = (length / spacing).ceil().max(1.0) as usize;
        (0..count).map(move |index| start.lerp(end, index as f64 / count as f64))
    };
    for at in along(BAR_SPACING_M) {
        upright(builder, site.point(at, FENCE_FOOT_M), 0.03, FENCE_HEIGHT_M);
    }
    for at in along(POST_SPACING_M) {
        upright(builder, site.point(at, BASE_M), 0.1, FENCE_HEIGHT_M + 0.25);
    }
    for height in [FENCE_FOOT_M + 0.2, FENCE_FOOT_M + FENCE_HEIGHT_M - 0.15] {
        let rail = [start, end].map(|at| site.point(at, height));
        builder.beam(rail, 0.05, 0.05, IRON, PLAIN);
    }
}

pub fn build(builder: &mut Builder, site: &Site, edges: &[Edge]) {
    for edge in edges {
        let flat = site.flatten(&edge.line);
        let ends = [flat[0], flat[1]];
        if ends[0].distance(ends[1]) < 0.05 {
            continue;
        }
        let raised = |height: f64| ends.map(|at| site.point(at, height));
        match edge.kind {
            EdgeKind::Kerb => builder.beam(raised(BASE_M), 0.18, 0.23, KERB_STONE, PLAIN),
            EdgeKind::PaintedKerb => builder.beam(raised(BASE_M), 0.26, 0.34, KERB_YELLOW, WORN),
            EdgeKind::Rim => builder.beam(raised(BASE_M), 0.4, 0.34, RIM_STONE, PLAIN),
            EdgeKind::Wall => builder.beam(raised(0.0), 0.2, 2.1, PLASTER, PLAIN),
            EdgeKind::Fence => fence(builder, site, ends),
        }
    }
}
