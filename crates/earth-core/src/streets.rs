use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3};

use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;
use crate::vector_tiles::{Street, StreetClass};

pub const WIDEST_HALF_WIDTH_M: f64 = 32.0;
pub const LONGEST_SIDE: f64 = 2.0;
const LONGEST_PIECE_M: f64 = 20.0;
const SHORTEST_PIECE_M: f64 = 0.05;
const HIGHEST_DRAW_ORDER: f64 = 17.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i8)]
pub enum StreetSurface {
    Asphalt = 0,
    Pavement = 64,
    Earth = 127,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct StreetVertex {
    pub position: [i16; 3],
    pub half_width: i16,
    pub side: [i8; 2],
    pub surface: i8,
    pub draw_order: i8,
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
    class: StreetClass,
}

impl StreetSurface {
    pub fn of(class: StreetClass) -> Self {
        match class {
            StreetClass::Track | StreetClass::Path => Self::Earth,
            StreetClass::Pedestrian | StreetClass::LivingStreet | StreetClass::Cycleway => {
                Self::Pavement
            }
            _ => Self::Asphalt,
        }
    }
}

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
        for street in streets {
            if street.tunnel || street.class.draw_order() < lowest_draw_order {
                continue;
            }
            let line = center_line(&frame, street, &ground_m);
            let first = edges.len() as u32;
            for (index, position) in line.iter().enumerate() {
                let side = side_of(&line, index);
                edges.extend([side, -side].map(|side| Edge {
                    position: *position,
                    side,
                    half_width_m: street.width_m() / 2.0,
                    class: street.class,
                }));
            }
            for piece in 0..(line.len() as u32).saturating_sub(1) {
                indices.extend([0, 1, 2, 2, 1, 3].map(|corner| first + piece * 2 + corner));
            }
        }
        let reach = edges
            .iter()
            .fold(DVec3::ONE, |reach, edge| reach.max(edge.position.abs()));
        let quantize = |value: f64| (value.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16;
        let shorten = |value: f64| (value.clamp(-1.0, 1.0) * f64::from(i8::MAX)).round() as i8;
        let vertices = edges
            .iter()
            .map(|edge| StreetVertex {
                position: (edge.position / reach).to_array().map(quantize),
                half_width: quantize(edge.half_width_m / WIDEST_HALF_WIDTH_M),
                side: (edge.side / LONGEST_SIDE).to_array().map(shorten),
                surface: StreetSurface::of(edge.class) as i8,
                draw_order: shorten(f64::from(edge.class.draw_order()) / HIGHEST_DRAW_ORDER),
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

fn center_line(
    frame: &EnuFrame,
    street: &Street,
    ground_m: &impl Fn(f64, f64) -> f64,
) -> Vec<DVec3> {
    let mut line: Vec<DVec3> = Vec::new();
    for pair in street.points.windows(2) {
        let [start, end] = [pair[0], pair[1]].map(|[longitude, latitude]| {
            let position = Geodetic::new(latitude, longitude, 0.0).to_ecef();
            frame.from_ecef(position).truncate()
        });
        let length = start.distance(end);
        if length < SHORTEST_PIECE_M {
            continue;
        }
        let pieces = (length / LONGEST_PIECE_M).ceil() as usize;
        let first = usize::from(!line.is_empty());
        for piece in first..=pieces {
            let along = piece as f64 / pieces as f64;
            let longitude = pair[0][0] + (pair[1][0] - pair[0][0]) * along;
            let latitude = pair[0][1] + (pair[1][1] - pair[0][1]) * along;
            let height = ground_m(latitude, longitude);
            line.push(start.lerp(end, along).extend(height));
        }
    }
    if street.bridge {
        raise_bridge(&mut line);
    }
    line
}

fn raise_bridge(line: &mut [DVec3]) {
    let (Some(start), Some(end)) = (line.first().copied(), line.last().copied()) else {
        return;
    };
    let length: f64 = line.windows(2).map(flat_distance).sum();
    let mut walked = 0.0;
    let mut previous = start;
    for point in line {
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
mod tests {
    use super::*;

    fn street(bridge: bool, tunnel: bool, points: Vec<[f64; 2]>) -> Street {
        Street {
            id: 1,
            name: None,
            class: StreetClass::Primary,
            bridge,
            tunnel,
            oneway: false,
            layer: 0,
            source_width_m: None,
            points,
        }
    }

    fn tile() -> TileId {
        TileId::containing(14, -8.12, -34.9)
    }

    fn eastward() -> Vec<[f64; 2]> {
        vec![[-34.900, -8.12], [-34.899, -8.12]]
    }

    fn heights(mesh: &StreetMesh) -> Vec<f64> {
        let scale = mesh.reach.z / f64::from(i16::MAX);
        let heights = mesh.vertices.iter().step_by(2);
        heights
            .map(|vertex| f64::from(vertex.position[2]) * scale)
            .collect()
    }

    #[test]
    fn follows_the_ground_in_short_pieces() {
        let ground = |_: f64, longitude: f64| (longitude + 34.9) * 10_000.0;
        let mesh = StreetMesh::build(tile(), &[street(false, false, eastward())], 0, ground);
        assert_eq!(mesh.vertices.len(), 14);
        assert_eq!(mesh.indices.len(), 6 * 6);
        let heights = heights(&mesh);
        assert!(heights.is_sorted());
        assert!((heights[6] - 10.0).abs() < 0.01 && (heights[3] - 5.0).abs() < 0.01);
    }

    #[test]
    fn bridges_cross_over_the_water_and_tunnels_are_hidden() {
        let valley = |_: f64, longitude: f64| {
            if (-34.8998..-34.8992).contains(&longitude) {
                -1.0
            } else {
                4.0
            }
        };
        let bridge = StreetMesh::build(tile(), &[street(true, false, eastward())], 0, valley);
        assert!(heights(&bridge).iter().all(|h| (h - 4.0).abs() < 0.01));
        let road = StreetMesh::build(tile(), &[street(false, false, eastward())], 0, valley);
        assert!(heights(&road).iter().any(|h| *h < 0.0));
        let tunnel = StreetMesh::build(tile(), &[street(false, true, eastward())], 0, valley);
        assert!(tunnel.indices.is_empty());
    }

    #[test]
    fn corners_keep_the_width_and_minor_streets_can_be_skipped() {
        let corner = vec![[-34.9, -8.12], [-34.8999, -8.12], [-34.8999, -8.1199]];
        let streets = [street(false, false, corner)];
        let mesh = StreetMesh::build(tile(), &streets, 0, |_, _| 0.0);
        let [east, north] = mesh.vertices[2].side.map(f64::from);
        let length = east.hypot(north) / f64::from(i8::MAX) * LONGEST_SIDE;
        assert!((length - 2.0_f64.sqrt()).abs() < 0.05, "{length}");
        let highways = StreetMesh::build(tile(), &streets, 14, |_, _| 0.0);
        assert!(highways.indices.is_empty());
    }
}
