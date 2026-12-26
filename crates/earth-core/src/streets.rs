use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3};

use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, Sidewalk, Street, StreetClass};

mod surface;

pub use surface::{StreetSurface, has_cycle_lane, is_estimated};
use surface::{cycle_lanes, look_of};

pub const WIDEST_HALF_WIDTH_M: f64 = 32.0;
pub const LONGEST_SIDE: f64 = 2.0;
pub const LIFT_M: f64 = 0.35;
pub const LIFT_BY_CLASS_M: f64 = 0.35;
const LONGEST_PIECE_M: f64 = 20.0;
const SHORTEST_PIECE_M: f64 = 0.05;
const HIGHEST_DRAW_ORDER: f64 = 17.0;
const SIDEWALK_WIDTH_M: f64 = 1.2;
const JUNCTION_MARGIN_M: f64 = 1.0;
const NO_JUNCTION_M: f64 = 3_000.0;
const CLEARANCE_UNIT_M: f64 = 0.1;
const MOST_TURN_LANES: usize = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct StreetVertex {
    pub position: [i16; 3],
    pub half_width: i16,
    pub side: [i8; 2],
    pub surface: i8,
    pub draw_order: i8,
    pub along_m: f32,
    pub clearance: [i16; 2],
    pub paint: u32,
    pub look: u32,
}

pub struct StreetMesh {
    pub center: DVec3,
    pub axes: [DVec3; 3],
    pub reach: DVec3,
    pub vertices: Vec<StreetVertex>,
    pub indices: Vec<u32>,
}

struct Edge {
    position: DVec3,
    side: DVec2,
    half_width_m: f64,
    surface: StreetSurface,
    draw_order: u8,
    along_m: f64,
    clearance_m: [f64; 2],
    paint: u32,
    look: u32,
}

struct LinePoint {
    position: DVec3,
    node: Option<usize>,
}

type Arms = HashMap<[u64; 2], Vec<(i64, f64)>>;

impl StreetMesh {
    pub fn build(
        tile: TileId,
        streets: &[Street],
        lowest_draw_order: u8,
        ground_m: impl Fn(f64, f64) -> f64,
    ) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let mut edges: Vec<Edge> = Vec::new();
        let mut indices = Vec::new();
        let is_close = lowest_draw_order == 0;
        let arms = if is_close {
            junction_arms(streets)
        } else {
            Arms::new()
        };
        for street in streets {
            if street.tunnel || street.class.draw_order() < lowest_draw_order {
                continue;
            }
            let line = center_line(&frame, street, &ground_m);
            let positions: Vec<DVec3> = line.iter().map(|point| point.position).collect();
            let sides: Vec<DVec2> = (0..line.len()).map(|i| side_of(&positions, i)).collect();
            let half_width_m = street.width_m() / 2.0;
            let surface = StreetSurface::of(street.class, street.marks.surface.as_deref());
            let paint = if is_close && surface.takes_paint() {
                paint_of(street)
            } else {
                0
            };
            let cycle = if is_close {
                cycle_lanes(street, surface)
            } else {
                0
            };
            let look = look_of(street);
            let ribbon = Edge {
                position: DVec3::ZERO,
                side: DVec2::ZERO,
                half_width_m,
                surface,
                draw_order: street.class.draw_order(),
                along_m: 0.0,
                clearance_m: [NO_JUNCTION_M; 2],
                paint,
                look: look | cycle,
            };
            let junctions = if paint == 0 && cycle == 0 {
                Vec::new()
            } else {
                junctions_of(street, &line, &arms)
            };
            let from_m = street.marks.paint_from_m.unwrap_or(0.0);
            extrude(
                &mut edges,
                &mut indices,
                &ribbon,
                &positions,
                &sides,
                from_m,
                &junctions,
            );
            let shifts: &[f64] = match street.marks.sidewalk.filter(|_| is_close) {
                Some(Sidewalk::Left) => &[1.0],
                Some(Sidewalk::Right) => &[-1.0],
                Some(Sidewalk::Both) => &[1.0, -1.0],
                None => &[],
            };
            for shift in shifts {
                let offset = shift * (half_width_m + SIDEWALK_WIDTH_M / 2.0);
                let shifted: Vec<DVec3> = positions
                    .iter()
                    .zip(&sides)
                    .map(|(position, side)| *position + (*side * offset).extend(0.0))
                    .collect();
                let walk = Edge {
                    half_width_m: SIDEWALK_WIDTH_M / 2.0,
                    surface: StreetSurface::Sidewalk,
                    draw_order: 0,
                    paint: 0,
                    look,
                    ..ribbon
                };
                extrude(&mut edges, &mut indices, &walk, &shifted, &sides, 0.0, &[]);
            }
        }
        let reach = edges
            .iter()
            .fold(DVec3::ONE, |reach, edge| reach.max(edge.position.abs()));
        let quantize = |value: f64| (value.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16;
        let shorten = |value: f64| (value.clamp(-1.0, 1.0) * f64::from(i8::MAX)).round() as i8;
        let tenths = |value: f64| (value / CLEARANCE_UNIT_M).round() as i16;
        let vertices = edges
            .iter()
            .map(|edge| StreetVertex {
                position: (edge.position / reach).to_array().map(quantize),
                half_width: quantize(edge.half_width_m / WIDEST_HALF_WIDTH_M),
                side: (edge.side / LONGEST_SIDE).to_array().map(shorten),
                surface: edge.surface as i8,
                look: edge.look,
                draw_order: shorten(f64::from(edge.draw_order) / HIGHEST_DRAW_ORDER),
                along_m: edge.along_m as f32,
                clearance: edge.clearance_m.map(tenths),
                paint: edge.paint,
            })
            .collect();
        Self {
            center: frame.origin,
            axes: [frame.east, frame.north, frame.up],
            reach,
            vertices,
            indices,
        }
    }
}

pub fn lift_m(draw_order: i8) -> f64 {
    LIFT_M + LIFT_BY_CLASS_M * f64::from(draw_order) / f64::from(i8::MAX)
}

fn center_line(
    frame: &EnuFrame,
    street: &Street,
    ground_m: &impl Fn(f64, f64) -> f64,
) -> Vec<LinePoint> {
    let mut line: Vec<LinePoint> = Vec::new();
    for (node, pair) in street.points.windows(2).enumerate() {
        let [start, end] = [pair[0], pair[1]].map(|[longitude, latitude]| {
            let position = Geodetic::new(latitude, longitude, 0.0).to_ecef();
            frame.from_ecef(position).truncate()
        });
        let length = start.distance(end);
        if length < SHORTEST_PIECE_M {
            if let Some(last) = line.last_mut() {
                last.node = Some(node + 1);
            }
            continue;
        }
        let pieces = (length / LONGEST_PIECE_M).ceil() as usize;
        let first = usize::from(!line.is_empty());
        for piece in first..=pieces {
            let along = piece as f64 / pieces as f64;
            let longitude = pair[0][0] + (pair[1][0] - pair[0][0]) * along;
            let latitude = pair[0][1] + (pair[1][1] - pair[0][1]) * along;
            let height = ground_m(latitude, longitude);
            line.push(LinePoint {
                position: start.lerp(end, along).extend(height),
                node: match piece {
                    0 => Some(node),
                    _ if piece == pieces => Some(node + 1),
                    _ => None,
                },
            });
        }
    }
    if street.bridge {
        raise_bridge(&mut line);
    }
    line
}

fn extrude(
    edges: &mut Vec<Edge>,
    indices: &mut Vec<u32>,
    ribbon: &Edge,
    line: &[DVec3],
    sides: &[DVec2],
    from_m: f64,
    junctions: &[(usize, f64, f64)],
) {
    if line.len() < 2 {
        return;
    }
    let mut along = vec![from_m];
    for pair in line.windows(2) {
        along.push(along[along.len() - 1] + flat_distance(pair));
    }
    let push = |edges: &mut Vec<Edge>, index: usize, previous: f64, next: f64| {
        let side = sides[index];
        let clearance_m = [along[index] - previous, next - along[index]]
            .map(|clearance| clearance.min(NO_JUNCTION_M));
        edges.extend([side, -side].map(|side| Edge {
            position: line[index],
            side,
            along_m: along[index],
            clearance_m,
            ..*ribbon
        }));
    };
    let none = (
        from_m - NO_JUNCTION_M,
        along[along.len() - 1] + NO_JUNCTION_M,
    );
    let after = |start: usize| {
        let previous = junctions
            .iter()
            .filter(|(index, _, _)| *index <= start)
            .map(|(_, at, gap)| at + gap)
            .fold(none.0, f64::max);
        let next = junctions
            .iter()
            .filter(|(index, _, _)| *index > start)
            .map(|(_, at, gap)| at - gap)
            .fold(none.1, f64::min);
        (previous, next)
    };
    let (mut previous, mut next) = after(0);
    push(edges, 0, previous, next);
    for index in 1..line.len() {
        push(edges, index, previous, next);
        let last = edges.len() as u32 - 4;
        indices.extend([0, 1, 2, 2, 1, 3].map(|corner| last + corner));
        let is_junction = junctions.iter().any(|(at, _, _)| *at == index);
        if is_junction && index + 1 < line.len() {
            (previous, next) = after(index);
            push(edges, index, previous, next);
        }
    }
}

fn node_key([longitude, latitude]: LongitudeLatitude) -> [u64; 2] {
    [longitude.to_bits(), latitude.to_bits()]
}

fn interrupts_marks(street: &Street) -> bool {
    !street.tunnel && street.class.draw_order() >= StreetClass::LivingStreet.draw_order()
}

fn junction_arms(streets: &[Street]) -> Arms {
    let mut arms = Arms::new();
    for street in streets.iter().filter(|street| interrupts_marks(street)) {
        for (index, point) in street.points.iter().enumerate() {
            let is_end = index == 0 || index + 1 == street.points.len();
            let entry = arms.entry(node_key(*point)).or_default();
            let arm = (street.id, street.width_m() / 2.0);
            entry.extend(std::iter::repeat_n(arm, if is_end { 1 } else { 2 }));
        }
    }
    arms
}

fn junctions_of(street: &Street, line: &[LinePoint], arms: &Arms) -> Vec<(usize, f64, f64)> {
    let mut along = street.marks.paint_from_m.unwrap_or(0.0);
    let mut junctions = Vec::new();
    for (index, point) in line.iter().enumerate() {
        if index > 0 {
            along += line[index - 1]
                .position
                .truncate()
                .distance(point.position.truncate());
        }
        let Some(meeting) = point
            .node
            .and_then(|n| arms.get(&node_key(street.points[n])))
        else {
            continue;
        };
        let others = meeting.iter().filter(|(id, _)| *id != street.id);
        let Some(widest) = others.map(|(_, half)| *half).reduce(f64::max) else {
            continue;
        };
        let gap = if meeting.len() > 2 {
            widest + JUNCTION_MARGIN_M
        } else {
            0.0
        };
        junctions.push((index, along, gap));
    }
    junctions
}

fn paint_of(street: &Street) -> u32 {
    if street.marks.paint_from_m.is_none() {
        return 0;
    }
    let (forward, backward) = street.lane_counts().unwrap_or((0, 0));
    if !street.oneway && forward == 0 {
        return 0;
    }
    let is_fast = matches!(street.class, StreetClass::Motorway | StreetClass::Trunk);
    let turns = street
        .marks
        .turn_lanes
        .as_deref()
        .filter(|_| street.oneway)
        .map(|text| text.split('|').map(turn_bits).collect::<Vec<_>>())
        .filter(|turns| turns.len() == usize::from(forward) && turns.len() <= MOST_TURN_LANES)
        .unwrap_or_default();
    let turns = turns
        .iter()
        .enumerate()
        .fold(0, |all, (lane, bits)| all | bits << (4 * lane));
    u32::from(forward)
        | u32::from(backward) << 3
        | u32::from(street.oneway) << 6
        | u32::from(is_fast) << 7
        | 1 << 8
        | turns << 9
}

fn turn_bits(lane: &str) -> u32 {
    let bits = lane.split(';').fold(0, |bits, turn| {
        bits | match turn {
            "left" | "slight_left" | "sharp_left" => 2,
            "right" | "slight_right" | "sharp_right" => 4,
            "reverse" => 8,
            _ => 1,
        }
    });
    bits.max(1)
}

fn raise_bridge(line: &mut [LinePoint]) {
    let (Some(first), Some(last)) = (line.first(), line.last()) else {
        return;
    };
    let (start, end) = (first.position, last.position);
    let length: f64 = line
        .windows(2)
        .map(|pair| flat_distance(&[pair[0].position, pair[1].position]))
        .sum();
    let mut walked = 0.0;
    let mut previous = start;
    for LinePoint {
        position: point, ..
    } in line
    {
        walked += previous.truncate().distance(point.truncate());
        previous = *point;
        let deck = start.z + (end.z - start.z) * walked / length;
        point.z = point.z.max(deck);
    }
}

fn flat_distance(pair: &[DVec3]) -> f64 {
    pair[0].truncate().distance(pair[1].truncate())
}

fn side_of(line: &[DVec3], index: usize) -> DVec2 {
    let direction =
        |from: usize, to: usize| (line[to].truncate() - line[from].truncate()).normalize_or_zero();
    let last = line.len() - 1;
    let before = direction(index.saturating_sub(1), index);
    let after = direction(index, (index + 1).min(last));
    let along = (before + after).normalize_or(if index == 0 { after } else { before });
    let reference = if index == 0 { after } else { before };
    let stretch = 1.0 / along.dot(reference).max(1.0 / LONGEST_SIDE);
    along.perp() * stretch
}

#[cfg(test)]
mod tests;
