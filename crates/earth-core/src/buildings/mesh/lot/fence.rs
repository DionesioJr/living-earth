use glam::{DVec2, DVec3};

use super::super::code::{Role, YARD_FLOOR_FINISH, house_code};
use super::super::{Corner, MeshBuilder, decimetres};
use super::style::LotStyle;
use super::{Edge, PIECE_M, Span};
use crate::buildings::{Lot, LotEdge, SurfaceColor};
use crate::vector_tiles::LongitudeLatitude;

const SUNK_M: f64 = 0.4;
const FLOOR_LIFT_M: f64 = 0.08;
const BEND_M: f64 = 0.35;
const FLOOR_PATTERN_M: f64 = 2.0;

struct Paint {
    code: u16,
    color: SurfaceColor,
    height_m: f64,
}

impl LotStyle {
    fn wall_paint(&self, seed: u32) -> Paint {
        Paint {
            code: house_code(self.role, self.finish, 0, seed),
            color: self.wall,
            height_m: self.height_m,
        }
    }

    fn gate_paint(&self, seed: u32) -> Paint {
        Paint {
            code: house_code(Role::Gate, 0, 0, seed),
            color: self.gate,
            height_m: self.height_m - 0.05,
        }
    }
}

fn breaks(
    edge: [LongitudeLatitude; 2],
    [from, to]: [(f64, f64); 2],
    length: f64,
    ground_m: &impl Fn(f64, f64) -> f64,
    found: &mut Vec<(f64, f64)>,
) {
    let share = (from.0 + to.0) / 2.0;
    let [longitude, latitude] = between(edge, share);
    let height = ground_m(latitude, longitude);
    let bends = (height - (from.1 + to.1) / 2.0).abs() > BEND_M;
    if bends && (to.0 - from.0) * length > PIECE_M {
        breaks(edge, [from, (share, height)], length, ground_m, found);
        breaks(edge, [(share, height), to], length, ground_m, found);
    } else {
        found.push(to);
    }
}

fn profile(
    edge: [LongitudeLatitude; 2],
    [from, to]: [f64; 2],
    length: f64,
    ground_m: &impl Fn(f64, f64) -> f64,
) -> Vec<(f64, f64)> {
    let at = |share: f64| {
        let [longitude, latitude] = between(edge, share);
        (share, ground_m(latitude, longitude))
    };
    let first = at(from);
    let mut found = vec![first];
    breaks(edge, [first, at(to)], length, ground_m, &mut found);
    found
}

fn between([a, b]: [LongitudeLatitude; 2], share: f64) -> LongitudeLatitude {
    [a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share]
}

impl MeshBuilder {
    pub(super) fn add_fence_span(
        &mut self,
        edge: Edge,
        [start, end]: [DVec2; 2],
        span: Span,
        style: &LotStyle,
        seed: u32,
        ground_m: &impl Fn(f64, f64) -> f64,
    ) {
        let length = start.distance(end);
        let paint = if span.is_gate {
            style.gate_paint(seed)
        } else {
            style.wall_paint(seed)
        };
        let outward = DVec2::new(end.y - start.y, start.x - end.x).normalize_or_zero();
        let shares = [span.from / length, span.to / length];
        let posts: Vec<(DVec2, f64, f64)> =
            profile([edge.start, edge.end], shares, length, ground_m)
                .into_iter()
                .map(|(share, height)| (start.lerp(end, share), height, share * length - span.from))
                .collect();
        for pair in posts.windows(2) {
            let [first, last] = [pair[0], pair[1]];
            self.add_upright([first, last], outward, &paint);
            self.add_upright([last, first], -outward, &paint);
        }
    }

    fn add_upright(
        &mut self,
        [first, last]: [(DVec2, f64, f64); 2],
        outward: DVec2,
        paint: &Paint,
    ) {
        let base = self.corners.len() as u32;
        let wide = decimetres((last.2 - first.2).abs().max(first.0.distance(last.0)));
        let tall = decimetres(paint.height_m);
        let low = first.2.min(last.2);
        for (post, rise) in [
            (first, -SUNK_M),
            (last, -SUNK_M),
            (last, paint.height_m),
            (first, paint.height_m),
        ] {
            self.corners.push(Corner {
                position: post.0.extend(post.1 + rise),
                above_ground: rise,
                normal: outward.extend(0.0),
                has_known_height: false,
                color: Some(paint.color),
                facade: [decimetres(post.2 - low), wide, tall, paint.code],
            });
        }
        self.indices
            .extend([0, 1, 2, 0, 2, 3].map(|corner| base + corner));
    }

    pub(super) fn add_far_walls(
        &mut self,
        lot: &Lot,
        style: &LotStyle,
        seed: u32,
        ground_m: &impl Fn(f64, f64) -> f64,
    ) {
        let points = self.placed(&lot.points);
        let paint = style.wall_paint(seed);
        for (index, _) in lot
            .edges
            .iter()
            .enumerate()
            .filter(|(_, tag)| **tag == LotEdge::Front)
        {
            let next = (index + 1) % points.len();
            let [start, end] = [points[index], points[next]];
            let outward = DVec2::new(end.y - start.y, start.x - end.x).normalize_or_zero();
            let post = |point: DVec2, [longitude, latitude]: LongitudeLatitude, along: f64| {
                (point, ground_m(latitude, longitude), along)
            };
            self.add_upright(
                [
                    post(start, lot.points[index], 0.0),
                    post(end, lot.points[next], start.distance(end)),
                ],
                outward,
                &paint,
            );
        }
    }

    pub(super) fn add_floor(
        &mut self,
        lot: &Lot,
        style: &LotStyle,
        seed: u32,
        origin: DVec2,
        ground_m: &impl Fn(f64, f64) -> f64,
    ) {
        let mut ring: Vec<DVec2> = Vec::new();
        let mut heights: Vec<f64> = Vec::new();
        let points = self.placed(&lot.points);
        for (index, start) in points.iter().enumerate() {
            let next = (index + 1) % points.len();
            let edge = [lot.points[index], lot.points[next]];
            let found = profile(edge, [0.0, 1.0], start.distance(points[next]), ground_m);
            for &(share, height) in &found[..found.len() - 1] {
                ring.push(start.lerp(points[next], share));
                heights.push(height + FLOOR_LIFT_M);
            }
        }
        let flat: Vec<[f64; 2]> = ring.iter().map(|point| point.to_array()).collect();
        let mut triangles: Vec<u32> = Vec::new();
        self.earcut.earcut_slice(&flat, &[], &mut triangles);
        let code = house_code(Role::Roof, YARD_FLOOR_FINISH, style.floor.code(), seed);
        let first = self.corners.len() as u32;
        for (point, height) in ring.iter().zip(&heights) {
            let local = (*point - origin).rem_euclid(DVec2::splat(64.0));
            self.corners.push(Corner {
                position: point.extend(*height),
                above_ground: FLOOR_PATTERN_M + local.y.min(30.0),
                normal: DVec3::Z,
                has_known_height: false,
                color: Some(style.floor.color()),
                facade: [decimetres(local.x), 0, 0, code],
            });
        }
        for [a, b, c] in triangles.as_chunks::<3>().0 {
            let [start, middle, end] = [a, b, c].map(|index| ring[*index as usize]);
            let is_counterclockwise = (middle - start).perp_dot(end - start) > 0.0;
            let (b, c) = if is_counterclockwise { (b, c) } else { (c, b) };
            self.indices.extend([a, b, c].map(|index| first + index));
        }
    }
}
