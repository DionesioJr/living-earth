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
const CAUSEWAY_M: f64 = 1.3;
const QUAY_M: f64 = 0.45;
const QUAY_WOOD: Color = [0.15, 0.062, 0.042];
const WORN_CONCRETE: Color = [0.30, 0.28, 0.24];
const QUAY_STONE: Color = [0.42, 0.39, 0.33];
const RAIL_POST_SPACING_M: f64 = 1.9;
const FENCE_POST_SPACING_M: f64 = 2.7;
const POST_WOOD: Color = [0.075, 0.035, 0.018];
const PALE_ROPE: Color = [0.55, 0.52, 0.42];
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

fn quay_rail(builder: &mut Builder, site: &Site, [start, end]: [DVec2; 2]) {
    let footing = [start, end].map(|at| site.point(at, QUAY_M));
    builder.beam(footing, 0.5, 0.1, QUAY_STONE, WORN);
    let along = (end - start).normalize_or_zero();
    let count = (start.distance(end) / RAIL_POST_SPACING_M).ceil().max(1.0) as usize;
    for index in 0..count {
        let at = start.lerp(end, index as f64 / count as f64);
        let foot = site.point(at, QUAY_M + 0.1);
        builder.beam([foot, foot.moved(along * 0.24)], 0.22, 0.5, QUAY_WOOD, WORN);
    }
    let top = [start, end].map(|at| site.point(at, QUAY_M + 0.6));
    builder.beam(top, 0.34, 0.16, QUAY_WOOD, WORN);
}

fn post(builder: &mut Builder, foot: Point) {
    let ahead = foot.moved(DVec2::X * 0.16);
    builder.beam([foot, ahead], 0.16, 1.05, POST_WOOD, WORN);
}

fn rope_fence(builder: &mut Builder, site: &Site, [start, end]: [DVec2; 2]) {
    let count = (start.distance(end) / FENCE_POST_SPACING_M)
        .round()
        .max(1.0) as usize;
    for index in 0..count {
        let [from, to] = [index, index + 1].map(|step| start.lerp(end, step as f64 / count as f64));
        post(builder, site.point(from, CAUSEWAY_M));
        for top in [0.55, 0.92] {
            let hang = |share: f64| {
                let sag = 0.14 * 4.0 * share * (1.0 - share);
                site.point(from.lerp(to, share), CAUSEWAY_M + top - sag)
            };
            for piece in 0..4 {
                let ends = [piece, piece + 1].map(|step| hang(f64::from(step) / 4.0));
                builder.beam(ends, 0.04, 0.04, PALE_ROPE, WORN);
            }
        }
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
            EdgeKind::QuayRail => quay_rail(builder, site, ends),
            EdgeKind::SeaWall => {
                builder.beam(raised(CAUSEWAY_M), 0.45, 0.55, WORN_CONCRETE, WORN);
            }
            EdgeKind::WaterLimit => {}
            EdgeKind::RopeFence => rope_fence(builder, site, ends),
        }
    }
}
