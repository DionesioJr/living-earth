use glam::{DVec2, DVec3};

use super::{HIGHEST_DRAW_ORDER, LONGEST_PIECE_M, LONGEST_SIDE, SHORTEST_PIECE_M};
use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, Street};

pub const ROAD_LIFT_M: f64 = 0.35;
const LIFT_BY_CLASS_M: f64 = 0.01;
const LAID_LIFT_BY_CLASS_M: f64 = 0.35;

pub fn surface_lift_m(draw_order: u8) -> f64 {
    ROAD_LIFT_M + LIFT_BY_CLASS_M * f64::from(draw_order) / HIGHEST_DRAW_ORDER
}

pub fn drawn_lift_m(packed_draw_order: i8) -> f64 {
    ROAD_LIFT_M + LIFT_BY_CLASS_M * f64::from(packed_draw_order) / f64::from(i8::MAX)
}

pub(super) fn laid_lift_m(draw_order: u8) -> f64 {
    ROAD_LIFT_M + LAID_LIFT_BY_CLASS_M * f64::from(draw_order) / HIGHEST_DRAW_ORDER
}

pub struct Section {
    pub position: DVec2,
    pub side: DVec2,
    pub centre_m: f64,
    pub left_m: f64,
    pub right_m: f64,
    pub node: Option<usize>,
    pub yields: bool,
}

impl Section {
    pub fn edge_m(&self, across_m: f64) -> f64 {
        if across_m > 0.0 {
            self.left_m
        } else {
            self.right_m
        }
    }

    pub fn along_side(&self, across_m: f64) -> DVec2 {
        self.position + self.side * across_m
    }
}

struct LinePoint {
    position: DVec3,
    drops_m: [f64; 2],
    node: Option<usize>,
}

pub fn tile_frame(tile: TileId) -> EnuFrame {
    let bounds = tile.bounds();
    Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame()
}

pub fn drawn_sections(
    frame: &EnuFrame,
    street: &Street,
    ground_m: &impl Fn(f64, f64) -> f64,
) -> Vec<Section> {
    let line = if street.axis.is_empty() {
        ground_line(frame, street, ground_m)
    } else {
        profiled_line(frame, street)
    };
    if line.len() < 2 {
        return Vec::new();
    }
    let outer =
        |point: Option<LongitudeLatitude>| point.map(|point| local(frame, point, 0.0).truncate());
    let mut positions: Vec<DVec2> = line.iter().map(|point| point.position.truncate()).collect();
    let before = outer(street.before);
    if let Some(before) = before {
        positions.insert(0, before);
    }
    positions.extend(outer(street.after));
    line.iter()
        .enumerate()
        .map(|(index, point)| Section {
            position: point.position.truncate(),
            side: side_of(&positions, index + usize::from(before.is_some())),
            centre_m: point.position.z,
            left_m: point.position.z - point.drops_m[0],
            right_m: point.position.z - point.drops_m[1],
            node: point.node,
            yields: false,
        })
        .collect()
}

fn local(frame: &EnuFrame, [longitude, latitude]: LongitudeLatitude, height_m: f64) -> DVec3 {
    frame.from_ecef(Geodetic::new(latitude, longitude, height_m).to_ecef())
}

fn profiled_line(frame: &EnuFrame, street: &Street) -> Vec<LinePoint> {
    let mut next = 0;
    street
        .axis
        .iter()
        .map(|&[longitude, latitude, centimetres, left_mm, right_mm]| {
            let node = street.points[next..]
                .iter()
                .position(|point| *point == [longitude, latitude])
                .map(|found| next + found);
            next = node.unwrap_or(next);
            LinePoint {
                position: local(frame, [longitude, latitude], centimetres / 100.0),
                drops_m: [left_mm / 1000.0, right_mm / 1000.0],
                node,
            }
        })
        .collect()
}

fn ground_line(
    frame: &EnuFrame,
    street: &Street,
    ground_m: &impl Fn(f64, f64) -> f64,
) -> Vec<LinePoint> {
    let mut line: Vec<LinePoint> = Vec::new();
    let mut heights = Vec::new();
    for (node, pair) in street.points.windows(2).enumerate() {
        let [start, end] = [pair[0], pair[1]].map(|point| local(frame, point, 0.0).truncate());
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
            heights.push(ground_m(latitude, longitude));
            line.push(LinePoint {
                position: local(frame, [longitude, latitude], 0.0),
                drops_m: [0.0; 2],
                node: match piece {
                    0 => Some(node),
                    _ if piece == pieces => Some(node + 1),
                    _ => None,
                },
            });
        }
    }
    if street.bridge {
        raise_bridge(&line, &mut heights);
    }
    for (point, height) in line.iter_mut().zip(heights) {
        point.position.z += height;
    }
    line
}

fn raise_bridge(line: &[LinePoint], heights: &mut [f64]) {
    let (Some(&start), Some(&end)) = (heights.first(), heights.last()) else {
        return;
    };
    let steps: Vec<f64> = line
        .windows(2)
        .map(|pair| {
            pair[0]
                .position
                .truncate()
                .distance(pair[1].position.truncate())
        })
        .collect();
    let length: f64 = steps.iter().sum();
    let mut walked = 0.0;
    for (index, height) in heights.iter_mut().enumerate() {
        walked += index.checked_sub(1).map_or(0.0, |step| steps[step]);
        *height = height.max(start + (end - start) * walked / length);
    }
}

fn side_of(line: &[DVec2], index: usize) -> DVec2 {
    let direction = |from: usize, to: usize| (line[to] - line[from]).normalize_or_zero();
    let last = line.len() - 1;
    let before = direction(index.saturating_sub(1), index);
    let after = direction(index, (index + 1).min(last));
    let along = (before + after).normalize_or(if index == 0 { after } else { before });
    let reference = if index == 0 { after } else { before };
    let stretch = 1.0 / along.dot(reference).max(1.0 / LONGEST_SIDE);
    along.perp() * stretch
}
