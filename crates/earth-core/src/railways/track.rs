use glam::DVec2;

use super::builder::{
    ALWAYS, Builder, CONCRETE, Color, FAR, GRAVEL, NEAR, Node, PLAIN, Paint, SLEEPER, STEEL, STRIP,
    lefts, rectangle,
};
use super::mesh::RailwayDetail;
use super::{Bed, Power, Track, TrackKind};

pub const BALLAST_TOP_M: f64 = 0.50;
pub const RAIL_TOP_M: f64 = 0.72;
pub const DECK_DEPTH_M: f64 = 1.1;
const BALLAST_FOOT_M: f64 = -0.4;
const BALLAST_SHOULDER_M: f64 = 0.55;
const BALLAST_SLOPE_M: f64 = 0.8;
const EMBANKMENT_SLOPE: f64 = 1.4;
const SLEEPER_SPACING_M: f64 = 0.6;
const RAIL_HALF_WIDTH_M: f64 = 0.038;
const RAIL_HEIGHT_M: f64 = 0.17;
const EMBEDDED_FOOT_M: f64 = 0.05;
const DECK_HALF_WIDTH_M: f64 = 1.45;
const PARAPET_M: f64 = 0.95;
const WIRE_M: f64 = 5.2;
const MESSENGER_M: f64 = 6.2;
const DROPPER_SPACING_M: f64 = 9.0;

const GRAVEL_COLOR: Color = [0.20, 0.17, 0.145];
const OLD_GRAVEL_COLOR: Color = [0.17, 0.12, 0.08];
const EARTH_COLOR: Color = [0.19, 0.12, 0.07];
const BANK_COLOR: Color = [0.13, 0.12, 0.06];
const RAIL_HEAD: Color = [0.32, 0.30, 0.28];
const RAIL_SIDE: Color = [0.11, 0.065, 0.045];
const RUST: Color = [0.16, 0.070, 0.035];
const SLEEPER_CONCRETE: Color = [0.27, 0.25, 0.22];
const SLEEPER_WOOD: Color = [0.085, 0.052, 0.032];
const DECK_COLOR: Color = [0.34, 0.33, 0.29];
const WIRE_COLOR: Color = [0.045, 0.035, 0.028];
const THIRD_RAIL_COVER: Color = [0.55, 0.38, 0.04];

struct Gauge {
    half: f64,
    crest: f64,
    foot: f64,
}

pub fn build(builder: &mut Builder, track: &Track, path: &[Node], detail: RailwayDetail) {
    if path.len() < 2 {
        return;
    }
    let half = track.gauge / 2.0;
    let crest = half + BALLAST_SHOULDER_M;
    let gauge = Gauge {
        half,
        crest,
        foot: crest + BALLAST_SLOPE_M,
    };
    match track.kind {
        TrackKind::Abandoned => {
            let trace = Paint::new(EARTH_COLOR, GRAVEL);
            builder.sweep(path, &[(-1.5, 0.07), (1.5, 0.07)], trace);
            return;
        }
        TrackKind::Tram => {}
        _ => match track.bed {
            Bed::Ballast => ballast(builder, track, path, &gauge, detail),
            Bed::Deck => deck(builder, track, path, &gauge, detail),
            Bed::Crossing => {}
        },
    }
    if detail == RailwayDetail::Far {
        return;
    }
    rails(builder, track, path, &gauge);
    if track.bed != Bed::Crossing && track.kind != TrackKind::Tram {
        sleepers(builder, track, path, &gauge);
    }
    match track.power {
        Some(Power::Wire) => wires(builder, path),
        Some(Power::Third) => third_rail(builder, path, &gauge),
        None => {}
    }
}

fn gravel_of(track: &Track) -> Color {
    if track.kind == TrackKind::Disused {
        OLD_GRAVEL_COLOR
    } else {
        GRAVEL_COLOR
    }
}

fn ballast(
    builder: &mut Builder,
    track: &Track,
    path: &[Node],
    gauge: &Gauge,
    detail: RailwayDetail,
) {
    let color = gravel_of(track);
    let sides = Paint::new(color, GRAVEL);
    for side in [-1.0, 1.0] {
        builder.sweep(
            path,
            &[
                (side * gauge.foot, BALLAST_FOOT_M),
                (side * gauge.crest, BALLAST_TOP_M),
            ],
            sides,
        );
    }
    top(builder, track, path, gauge.crest, BALLAST_TOP_M, detail);
    bank(builder, path, gauge.foot);
}

fn top(
    builder: &mut Builder,
    track: &Track,
    path: &[Node],
    half_width: f64,
    height: f64,
    detail: RailwayDetail,
) {
    let mut class = ALWAYS;
    if detail == RailwayDetail::Near {
        let gravel = Paint::new(gravel_of(track), GRAVEL).of(NEAR);
        builder.sweep(path, &[(-half_width, height), (half_width, height)], gravel);
        class = FAR;
    }
    let strip = Paint::new(gravel_of(track), STRIP).of(class);
    let unit = track.gauge / 2.0;
    let lefts = lefts(path);
    let mut along = 0.0;
    for index in 0..path.len() - 1 {
        let next = along + path[index].at.distance(path[index + 1].at);
        let corner = |node: usize, side: f64| {
            path[node]
                .moved(lefts[node] * (side * half_width))
                .corner(height)
        };
        let uv = |side: f64, along: f64| DVec2::new(side * half_width / unit, along);
        builder.quad_mapped(
            [
                corner(index, -1.0),
                corner(index + 1, -1.0),
                corner(index + 1, 1.0),
                corner(index, 1.0),
            ],
            [
                uv(-1.0, along),
                uv(-1.0, next),
                uv(1.0, next),
                uv(1.0, along),
            ],
            strip,
        );
        along = next;
    }
}

fn bank(builder: &mut Builder, path: &[Node], foot: f64) {
    let earth = Paint::new(BANK_COLOR, GRAVEL);
    let lefts = lefts(path);
    for index in 0..path.len() - 1 {
        let ends = [index, index + 1];
        if ends.iter().all(|node| path[*node].lift < 0.25) {
            continue;
        }
        for side in [-1.0, 1.0] {
            let upper = |node: usize| {
                path[node]
                    .moved(lefts[node] * (side * foot))
                    .corner(BALLAST_FOOT_M)
            };
            let lower = |node: usize| {
                let out = foot + path[node].lift * EMBANKMENT_SLOPE;
                let mut corner = path[node].moved(lefts[node] * (side * out)).corner(0.0);
                corner.above = -0.6;
                corner
            };
            builder.quad(
                [
                    lower(ends[0]),
                    lower(ends[1]),
                    upper(ends[1]),
                    upper(ends[0]),
                ],
                earth,
            );
        }
    }
}

fn deck(builder: &mut Builder, track: &Track, path: &[Node], gauge: &Gauge, detail: RailwayDetail) {
    let half = gauge.half + DECK_HALF_WIDTH_M;
    let concrete = Paint::new(DECK_COLOR, CONCRETE);
    let slab = BALLAST_TOP_M - 0.18;
    let under = slab - DECK_DEPTH_M;
    builder.sweep(path, &[(-half, under), (half, under)], concrete);
    for side in [-1.0, 1.0] {
        builder.sweep(
            path,
            &[
                (side * half, under),
                (side * half, slab + PARAPET_M),
                (side * (half - 0.2), slab + PARAPET_M),
                (side * (half - 0.2), slab),
            ],
            concrete,
        );
    }
    builder.sweep(path, &[(-half, slab), (half, slab)], concrete);
    top(
        builder,
        track,
        path,
        gauge.half + 0.5,
        BALLAST_TOP_M,
        detail,
    );
}

fn rails(builder: &mut Builder, track: &Track, path: &[Node], gauge: &Gauge) {
    let is_disused = track.kind == TrackKind::Disused;
    let head = Paint::new(if is_disused { RUST } else { RAIL_HEAD }, STEEL).of(NEAR);
    let side = Paint::new(if is_disused { RUST } else { RAIL_SIDE }, PLAIN).of(NEAR);
    let bottom = if track.bed == Bed::Crossing {
        EMBEDDED_FOOT_M
    } else {
        RAIL_TOP_M - RAIL_HEIGHT_M
    };
    for rail in [-1.0, 1.0] {
        let centre = rail * (gauge.half + RAIL_HALF_WIDTH_M);
        let [left, right] = [centre - RAIL_HALF_WIDTH_M, centre + RAIL_HALF_WIDTH_M];
        builder.sweep(path, &[(left, bottom), (left, RAIL_TOP_M)], side);
        builder.sweep(path, &[(left, RAIL_TOP_M), (right, RAIL_TOP_M)], head);
        builder.sweep(path, &[(right, RAIL_TOP_M), (right, bottom)], side);
    }
}

fn sleepers(builder: &mut Builder, track: &Track, path: &[Node], gauge: &Gauge) {
    let is_wood = matches!(track.kind, TrackKind::Disused | TrackKind::Rail);
    let color = if is_wood {
        SLEEPER_WOOD
    } else {
        SLEEPER_CONCRETE
    };
    let paint = Paint::new(color, SLEEPER).of(NEAR);
    let length = 2.0 * gauge.half + 0.95;
    every(path, SLEEPER_SPACING_M, |node, along| {
        builder.block(
            rectangle(node.at, along, length, 0.26),
            node,
            [BALLAST_TOP_M - 0.05, RAIL_TOP_M - RAIL_HEIGHT_M],
            paint,
        );
    });
}

pub fn every(path: &[Node], spacing: f64, mut visit: impl FnMut(Node, DVec2)) {
    let mut wanted = spacing / 2.0;
    for pair in path.windows(2) {
        let length = pair[0].at.distance(pair[1].at);
        let along = (pair[1].at - pair[0].at).normalize_or(DVec2::X);
        while wanted <= length {
            visit(pair[0].towards(pair[1], wanted / length), along);
            wanted += spacing;
        }
        wanted -= length;
    }
}

fn wires(builder: &mut Builder, path: &[Node]) {
    let paint = Paint::new(WIRE_COLOR, PLAIN).of(NEAR);
    for height in [WIRE_M, MESSENGER_M] {
        let top = RAIL_TOP_M + height;
        builder.sweep(path, &[(0.0, top - 0.018), (0.0, top + 0.018)], paint);
        builder.sweep(path, &[(-0.012, top), (0.012, top)], paint);
    }
    every(path, DROPPER_SPACING_M, |node, along| {
        builder.block(
            rectangle(node.at, along, 0.016, 0.016),
            node,
            [RAIL_TOP_M + WIRE_M, RAIL_TOP_M + MESSENGER_M],
            paint,
        );
    });
}

fn third_rail(builder: &mut Builder, path: &[Node], gauge: &Gauge) {
    let lateral = gauge.half + 0.45;
    let top = RAIL_TOP_M + 0.05;
    let steel = Paint::new(RAIL_SIDE, STEEL).of(NEAR);
    let cover = Paint::new(THIRD_RAIL_COVER, PLAIN).of(NEAR);
    builder.sweep(
        path,
        &[(lateral - 0.04, top - 0.15), (lateral - 0.04, top)],
        steel,
    );
    builder.sweep(path, &[(lateral - 0.04, top), (lateral + 0.04, top)], steel);
    builder.sweep(
        path,
        &[(lateral - 0.09, top + 0.09), (lateral + 0.09, top + 0.09)],
        cover,
    );
}
