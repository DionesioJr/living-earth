use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3};

use crate::geodesy::{EnuFrame, Geodetic};

use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, Sidewalk, Street, StreetClass};

mod extrude;
mod line;
mod road;
mod surface;

use extrude::{Mesh, Rail, Ribbon, VERGE_BIT};
pub use line::{ROAD_LIFT_M, Section, drawn_lift_m, drawn_sections, surface_lift_m, tile_frame};
pub use road::{RoadNetwork, RoadPoint};

pub use surface::{StreetSurface, has_cycle_lane, is_estimated};
use surface::{cycle_lanes, look_of};

pub const WIDEST_HALF_WIDTH_M: f64 = 32.0;
pub const LONGEST_SIDE: f64 = 2.0;
const LONGEST_PIECE_M: f64 = 20.0;
const SHORTEST_PIECE_M: f64 = 0.05;
const HIGHEST_DRAW_ORDER: f64 = 17.0;
const SIDEWALK_WIDTH_M: f64 = 1.2;
const JUNCTION_MARGIN_M: f64 = 1.0;
const NO_JUNCTION_M: f64 = 3_000.0;
const CLEARANCE_UNIT_M: f64 = 0.1;
const MOST_TURN_LANES: usize = 4;
const KERB_M: f64 = 0.1;
const VERGE_WIDTH_M: f64 = 0.8;
const PATH_EDGE_WIDTH_M: f64 = 0.12;
const VERGE_UNDER_GROUND_M: f64 = 0.15;
const LARGEST_VERGE_DROP_M: f64 = 8.0;
const VERGE_UNDER_ROAD_M: f64 = 0.01;
const DECK_EDGE_M: f64 = 0.9;
const DECK_EDGE_OUT_M: f64 = 0.05;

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

type Arms = HashMap<[u64; 2], Vec<(i64, f64, u8)>>;

impl StreetMesh {
    pub fn build(
        tile: TileId,
        streets: &[Street],
        lowest_draw_order: u8,
        ground_m: impl Fn(f64, f64) -> f64,
    ) -> Self {
        let frame = tile_frame(tile);
        let mut mesh = Mesh::default();
        let is_close = lowest_draw_order == 0;
        let arms = if is_close {
            junction_arms(streets)
        } else {
            Arms::new()
        };
        let ground_at = |at: DVec2| {
            let point = frame.origin + frame.east * at.x + frame.north * at.y;
            let place = Geodetic::from_ecef(point);
            ground_m(place.latitude_deg, place.longitude_deg) - place.height_m
        };
        for street in streets {
            if street.tunnel || street.class.draw_order() < lowest_draw_order {
                continue;
            }
            let mut sections = drawn_sections(&frame, street, &ground_m);
            if sections.is_empty() {
                continue;
            }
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
            let ribbon = Ribbon {
                surface,
                draw_order: street.class.draw_order(),
                paint,
                look: look | cycle,
            };
            let junctions = if is_close {
                junctions_of(street, &sections, &arms)
            } else {
                Vec::new()
            };
            let along = along_of(&sections, street.marks.paint_from_m.unwrap_or(0.0));
            yield_to_wider_classes(&mut sections, &along, &junctions, street, &arms);
            let marked: &[_] = if paint == 0 && cycle == 0 {
                &[]
            } else {
                &junctions
            };
            mesh.extrude(ribbon, &sections, &along, marked, |index| {
                let section = &sections[index];
                let edge = |across_m| Rail {
                    across_m,
                    height_m: section.edge_m(across_m),
                };
                let crown = Rail {
                    across_m: 0.0,
                    height_m: section.centre_m,
                };
                if is_close {
                    vec![edge(half_width_m), crown, edge(-half_width_m)]
                } else {
                    vec![edge(half_width_m), edge(-half_width_m)]
                }
            });
            if !is_close {
                continue;
            }
            for shift in [1.0, -1.0] {
                let has_walk = matches!(
                    (street.marks.sidewalk, shift > 0.0),
                    (Some(Sidewalk::Both), _)
                        | (Some(Sidewalk::Left), true)
                        | (Some(Sidewalk::Right), false)
                );
                let edges = Edges {
                    sections: &sections,
                    along: &along,
                    junctions: &junctions,
                    half_width_m,
                    shift,
                    look,
                };
                if has_walk {
                    edges.walk(&mut mesh);
                }
                let reach_m = if has_walk { SIDEWALK_WIDTH_M } else { 0.0 };
                edges.verge(&mut mesh, street, surface, reach_m, &ground_at);
            }
        }
        Self::pack(frame, mesh)
    }

    fn pack(frame: EnuFrame, mesh: Mesh) -> Self {
        let reach = mesh
            .edges
            .iter()
            .fold(DVec3::ONE, |reach, edge| reach.max(edge.position.abs()));
        let quantize = |value: f64| (value.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16;
        let shorten = |value: f64| (value.clamp(-1.0, 1.0) * f64::from(i8::MAX)).round() as i8;
        let tenths = |value: f64| (value / CLEARANCE_UNIT_M).round() as i16;
        let vertices = mesh
            .edges
            .iter()
            .map(|edge| StreetVertex {
                position: (edge.position / reach).to_array().map(quantize),
                half_width: quantize(edge.half_width_m / WIDEST_HALF_WIDTH_M),
                side: (edge.side / LONGEST_SIDE).to_array().map(shorten),
                surface: edge.ribbon.surface as i8,
                look: edge.ribbon.look,
                draw_order: shorten(f64::from(edge.ribbon.draw_order) / HIGHEST_DRAW_ORDER),
                along_m: edge.along_m as f32,
                clearance: edge.clearance_m.map(tenths),
                paint: edge.ribbon.paint,
            })
            .collect();
        Self {
            center: frame.origin,
            axes: [frame.east, frame.north, frame.up],
            reach,
            vertices,
            indices: mesh.indices,
        }
    }
}

struct Edges<'a> {
    sections: &'a [Section],
    along: &'a [f64],
    junctions: &'a [(usize, f64, f64)],
    half_width_m: f64,
    shift: f64,
    look: u32,
}

impl Edges<'_> {
    fn pieces(&self) -> impl Iterator<Item = [usize; 2]> {
        (1..self.sections.len()).map(|end| [end - 1, end])
    }

    fn walk(&self, mesh: &mut Mesh) {
        let ribbon = Ribbon {
            surface: StreetSurface::Sidewalk,
            draw_order: 0,
            paint: 0,
            look: self.look | VERGE_BIT,
        };
        let inner = self.shift * self.half_width_m;
        let outer = self.shift * (self.half_width_m + SIDEWALK_WIDTH_M);
        let in_junction = |ends: &[usize; 2]| {
            let middle = (self.along[ends[0]] + self.along[ends[1]]) / 2.0;
            self.junctions
                .iter()
                .any(|(_, at, gap)| (middle - at).abs() < *gap)
        };
        for ends in self.pieces().filter(|ends| !in_junction(ends)) {
            for (from, to) in [
                ((inner, 0.0), (inner, KERB_M)),
                ((inner, KERB_M), (outer, KERB_M)),
            ] {
                mesh.strip(
                    ribbon,
                    ends.map(|end| {
                        let section = &self.sections[end];
                        let rail = |(across_m, above): (f64, f64)| Rail {
                            across_m,
                            height_m: section.edge_m(self.shift) + above,
                        };
                        (section, self.along[end], [rail(from), rail(to)])
                    }),
                );
            }
        }
    }

    fn verge(
        &self,
        mesh: &mut Mesh,
        street: &Street,
        surface: StreetSurface,
        walk_m: f64,
        ground_at: &impl Fn(DVec2) -> f64,
    ) {
        let is_for_walking = street.class.draw_order() <= StreetClass::Pedestrian.draw_order();
        let (surface, width_m) = match surface {
            StreetSurface::Earth | StreetSurface::Gravel => (surface, VERGE_WIDTH_M),
            _ if is_for_walking => (StreetSurface::Sidewalk, PATH_EDGE_WIDTH_M),
            _ => (StreetSurface::Sidewalk, VERGE_WIDTH_M),
        };
        let ribbon = Ribbon {
            surface,
            draw_order: 0,
            paint: 0,
            look: self.look | VERGE_BIT,
        };
        let inner_m = self.half_width_m + walk_m;
        let above = if walk_m > 0.0 {
            KERB_M
        } else {
            -VERGE_UNDER_ROAD_M
        };
        let rails = |end: usize| {
            let section = &self.sections[end];
            let top = section.edge_m(self.shift) + above;
            let (out_m, bottom) = if street.bridge {
                (inner_m + DECK_EDGE_OUT_M, top - DECK_EDGE_M)
            } else {
                let out_m = inner_m + width_m;
                let beside = ground_at(section.along_side(self.shift * out_m));
                (
                    out_m,
                    (beside - ROAD_LIFT_M - VERGE_UNDER_GROUND_M)
                        .clamp(top - LARGEST_VERGE_DROP_M, top),
                )
            };
            [(inner_m, top), (out_m, bottom)].map(|(across_m, height_m)| Rail {
                across_m: self.shift * across_m,
                height_m,
            })
        };
        for ends in self.pieces() {
            mesh.strip(
                ribbon,
                ends.map(|end| (&self.sections[end], self.along[end], rails(end))),
            );
        }
    }
}

fn along_of(sections: &[Section], from_m: f64) -> Vec<f64> {
    let mut along = vec![from_m];
    for pair in sections.windows(2) {
        along.push(along[along.len() - 1] + pair[0].position.distance(pair[1].position));
    }
    along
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
            let order = street.class.draw_order();
            let arm = (street.id, street.width_m() / 2.0, order);
            entry.extend(std::iter::repeat_n(arm, if is_end { 1 } else { 2 }));
        }
    }
    arms
}

fn junctions_of(street: &Street, line: &[Section], arms: &Arms) -> Vec<(usize, f64, f64)> {
    let mut along = street.marks.paint_from_m.unwrap_or(0.0);
    let mut junctions = Vec::new();
    for (index, point) in line.iter().enumerate() {
        if index > 0 {
            along += line[index - 1].position.distance(point.position);
        }
        let Some(meeting) = point
            .node
            .and_then(|n| arms.get(&node_key(street.points[n])))
        else {
            continue;
        };
        let others = meeting.iter().filter(|(id, _, _)| *id != street.id);
        let Some(widest) = others.map(|(_, half, _)| *half).reduce(f64::max) else {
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

fn yield_to_wider_classes(
    sections: &mut [Section],
    along: &[f64],
    junctions: &[(usize, f64, f64)],
    street: &Street,
    arms: &Arms,
) {
    let order = street.class.draw_order();
    for &(index, at, gap) in junctions {
        let meeting = sections[index]
            .node
            .and_then(|node| arms.get(&node_key(street.points[node])));
        if !meeting.is_some_and(|arms| arms.iter().any(|arm| arm.2 > order)) {
            continue;
        }
        for (section, walked) in sections.iter_mut().zip(along) {
            section.yields |= (walked - at).abs() <= gap;
        }
    }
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

#[cfg(test)]
mod tests;
