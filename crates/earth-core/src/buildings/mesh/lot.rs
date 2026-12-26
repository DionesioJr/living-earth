mod fence;
mod style;

use glam::DVec2;

use super::{BuildingDetail, MeshBuilder};
use crate::buildings::{Building, LotEdge, LotKind, StyleBook};
use crate::geodesy::Geodetic;
use crate::vector_tiles::LongitudeLatitude;

pub(super) use style::LotStyle;

const DOOR_GATE_M: f64 = 1.1;
const GARAGE_GATE_M: f64 = 2.8;
const SHORTEST_GATED_M: f64 = 1.8;
const PIECE_M: f64 = 5.0;
const FRONT_ROOM_M: f64 = 0.5;

#[derive(Clone, Copy, Debug)]
pub(super) struct Doorway {
    pub door: DVec2,
    pub garage: Option<DVec2>,
    pub outward: DVec2,
    pub wall: [DVec2; 2],
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Frontage {
    pub doorway: Option<Doorway>,
    pub is_fenced: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Span {
    pub from: f64,
    pub to: f64,
    pub is_gate: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Edge {
    pub start: LongitudeLatitude,
    pub end: LongitudeLatitude,
}

pub(super) fn spans(length: f64, wanted: &[(f64, f64)]) -> Vec<Span> {
    let mut gates: Vec<(f64, f64)> = wanted
        .iter()
        .filter(|(_, width)| length >= width + 0.3)
        .map(|&(middle, width)| {
            let from = (middle - width / 2.0).clamp(0.15, length - width - 0.15);
            (from, from + width)
        })
        .collect();
    gates.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut found = Vec::new();
    let mut at = 0.0;
    for (from, to) in gates {
        if from < at {
            continue;
        }
        found.push(Span {
            from: at,
            to: from,
            is_gate: false,
        });
        found.push(Span {
            from,
            to,
            is_gate: true,
        });
        at = to;
    }
    found.push(Span {
        from: at,
        to: length,
        is_gate: false,
    });
    found.retain(|span| span.to - span.from > 0.05);
    found
}

impl MeshBuilder {
    pub(super) fn front_room(&self, building: &Building, outline: &[DVec2], front: DVec2) -> f64 {
        let reach = |points: &[DVec2]| {
            points
                .iter()
                .map(|point| point.dot(front))
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let house = reach(outline);
        building
            .lots
            .iter()
            .filter(|lot| lot.kind.has_floor() && lot.kind != LotKind::Vacant)
            .map(|lot| reach(&self.placed(&lot.points)) - house)
            .fold(0.0, f64::max)
    }

    pub(super) fn has_front_yard(
        &self,
        building: &Building,
        outline: &[DVec2],
        front: DVec2,
    ) -> bool {
        self.front_room(building, outline, front) >= FRONT_ROOM_M
    }

    pub(super) fn add_lots(
        &mut self,
        building: &Building,
        Frontage { doorway, is_fenced }: Frontage,
        detail: BuildingDetail,
        styles: &StyleBook,
        ground_m: &impl Fn(f64, f64) -> f64,
    ) {
        if !(detail.has_yards || detail.has_far_walls) {
            return;
        }
        for lot in &building.lots {
            let points = self.placed(&lot.points);
            let Some(&first) = points.first() else {
                continue;
            };
            let seed = seed_of(lot.points[0]);
            let style = LotStyle::of(lot.kind, seed, styles.houses());
            if detail.has_far_walls && !detail.has_yards {
                self.add_far_walls(lot, &style, seed, ground_m);
                continue;
            }
            if lot.kind.has_floor() && !detail.is_solid {
                self.add_floor(lot, &style, seed, first, ground_m);
            }
            let mut is_gated = false;
            for (index, tag) in lot.edges.iter().enumerate() {
                if *tag == LotEdge::Open || (is_fenced && *tag == LotEdge::Front) {
                    continue;
                }
                let next = (index + 1) % points.len();
                let edge = Edge {
                    start: lot.points[index],
                    end: lot.points[next],
                };
                let [start, end] = [points[index], points[next]];
                let length = start.distance(end);
                let wanted = if *tag == LotEdge::Front && !is_gated && length >= SHORTEST_GATED_M {
                    is_gated = true;
                    gates_for(doorway, [start, end], seed)
                } else {
                    Vec::new()
                };
                for span in spans(length, &wanted) {
                    if span.is_gate && detail.is_solid {
                        continue;
                    }
                    self.add_fence_span(edge, [start, end], span, &style, seed, ground_m);
                }
            }
        }
    }

    fn placed(&self, points: &[LongitudeLatitude]) -> Vec<DVec2> {
        points
            .iter()
            .map(|&[longitude, latitude]| {
                let position = Geodetic::new(latitude, longitude, 0.0).to_ecef();
                self.frame.from_ecef(position).truncate()
            })
            .collect()
    }

    pub(super) fn geographic(&self, at: DVec2) -> (f64, f64) {
        let place = Geodetic::from_ecef(self.frame.to_ecef(at.extend(0.0)));
        (place.latitude_deg, place.longitude_deg)
    }
}

fn gates_for(doorway: Option<Doorway>, [start, end]: [DVec2; 2], seed: u32) -> Vec<(f64, f64)> {
    let length = start.distance(end);
    let along = (end - start) / length;
    let facing = |point: DVec2| {
        let at = (point - start).dot(along);
        (0.0..=length).contains(&at).then_some(at)
    };
    let mut wanted = Vec::new();
    if let Some(doorway) = doorway {
        wanted.extend(facing(doorway.door).map(|at| (at, DOOR_GATE_M)));
        wanted.extend(
            doorway
                .garage
                .and_then(facing)
                .map(|at| (at, GARAGE_GATE_M)),
        );
    }
    if wanted.is_empty() {
        let share = [0.2, 0.5, 0.8][seed as usize % 3];
        let width = if length >= 5.5 && !seed.is_multiple_of(4) {
            GARAGE_GATE_M
        } else {
            DOOR_GATE_M
        };
        wanted.push((length * share, width));
    }
    wanted
}

fn seed_of([longitude, latitude]: LongitudeLatitude) -> u32 {
    let [east, north] = [longitude, latitude].map(|value| (value * 1e6).round() as i64 as u32);
    crate::buildings::houses::draw(east.wrapping_mul(31) ^ north, 40)
}

#[cfg(test)]
mod tests;
