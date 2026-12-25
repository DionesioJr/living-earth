use bytemuck::{Pod, Zeroable};
use earcut::Earcut;
use glam::{DVec2, DVec3};

use super::outline::{enclosing_rectangle, simplified};
use super::{Building, FOUNDATION_M, Facade, SurfaceColor, UNKNOWN_HEIGHT_M};
use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;
use crate::vector_tiles::LongitudeLatitude;

const SHORTEST_WALL_M: f64 = 0.01;
const OVERLAP_STEP_M: f64 = 0.012;

#[derive(Clone, Copy, Debug)]
pub struct BuildingDetail {
    pub smallest_box_m: f64,
    pub smallest_outline_m: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct BuildingVertex {
    pub position: [i16; 3],
    pub above_ground: i16,
    pub normal: [i8; 3],
    pub has_known_height: i8,
    pub color: [u8; 4],
    pub facade: [u16; 4],
}

pub struct BuildingMesh {
    pub center: DVec3,
    pub axes: [DVec3; 3],
    pub reach: DVec3,
    pub vertices: Vec<BuildingVertex>,
    pub indices: Vec<u32>,
}

struct Corner {
    position: DVec3,
    above_ground: f64,
    normal: DVec3,
    has_known_height: bool,
    color: Option<SurfaceColor>,
    facade: [u16; 4],
}

#[derive(Clone, Copy)]
struct Look {
    ground: f64,
    has_known_height: bool,
    color: Option<SurfaceColor>,
    facade: Facade,
}

struct MeshBuilder {
    frame: EnuFrame,
    earcut: Earcut<f64>,
    corners: Vec<Corner>,
    indices: Vec<u32>,
}

impl BuildingDetail {
    pub const FULL: Self = Self {
        smallest_box_m: 0.0,
        smallest_outline_m: 0.0,
    };
}

impl BuildingMesh {
    pub fn build(
        tile: TileId,
        buildings: &[Building],
        detail: BuildingDetail,
        ground_m: impl Fn(f64, f64) -> f64,
    ) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let mut builder = MeshBuilder {
            frame,
            earcut: Earcut::new(),
            corners: Vec::new(),
            indices: Vec::new(),
        };
        for building in buildings {
            builder.add(building, detail, &ground_m);
        }
        let reach = builder
            .corners
            .iter()
            .fold(DVec3::ONE, |reach, corner| reach.max(corner.position.abs()));
        let quantize = |value: f64| (value.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16;
        let vertices = builder
            .corners
            .iter()
            .map(|corner| BuildingVertex {
                position: (corner.position / reach).to_array().map(quantize),
                above_ground: quantize(corner.above_ground / reach.z),
                normal: corner
                    .normal
                    .to_array()
                    .map(|value| (value * f64::from(i8::MAX)).round() as i8),
                has_known_height: if corner.has_known_height { i8::MAX } else { 0 },
                color: corner
                    .color
                    .map_or([0; 4], |SurfaceColor([red, green, blue])| {
                        [red, green, blue, u8::MAX]
                    }),
                facade: corner.facade,
            })
            .collect();
        Self {
            center: frame.origin,
            axes: [frame.east, frame.north, frame.up],
            reach,
            vertices,
            indices: builder.indices,
        }
    }
}

impl MeshBuilder {
    fn add(
        &mut self,
        building: &Building,
        detail: BuildingDetail,
        ground_m: &impl Fn(f64, f64) -> f64,
    ) {
        let height = building.source_height_m.unwrap_or(UNKNOWN_HEIGHT_M);
        let rings: Vec<Vec<DVec2>> = building
            .rings
            .iter()
            .map(|ring| self.flatten(ring))
            .collect();
        let Some(outline) = rings.first().filter(|ring| ring.len() >= 3) else {
            return;
        };
        let (lowest, highest) = outline.iter().fold(
            (DVec2::INFINITY, DVec2::NEG_INFINITY),
            |(lowest, highest), point| (lowest.min(*point), highest.max(*point)),
        );
        let size = (height * lowest.distance(highest)).sqrt();
        if size < detail.smallest_box_m {
            return;
        }
        let shape: Vec<Vec<DVec2>> = if size < detail.smallest_outline_m {
            vec![enclosing_rectangle(outline)]
        } else {
            rings.iter().map(|ring| simplified(ring)).collect()
        };
        let grounds: Vec<f64> = building.rings[0]
            .iter()
            .map(|[longitude, latitude]| ground_m(*latitude, *longitude))
            .collect();
        let lowest_ground = grounds.iter().copied().fold(f64::INFINITY, f64::min);
        let ground = grounds.iter().sum::<f64>() / grounds.len() as f64;
        let bottom = match building.clearance_m.filter(|clearance| *clearance < height) {
            Some(clearance) => ground + clearance,
            None => lowest_ground - FOUNDATION_M,
        };
        let top = ground + height;
        let facade = Facade::of(building, area(outline));
        let look = |color| Look {
            facade,
            ground,
            has_known_height: building.source_height_m.is_some(),
            color,
        };
        let shape = spread(shape, f64::from(facade.seed % 8) * OVERLAP_STEP_M);
        for ring in &shape {
            self.add_walls(ring, [bottom, top], look(building.facade));
        }
        self.add_roof(&shape, top, look(building.roof));
    }

    fn flatten(&self, ring: &[LongitudeLatitude]) -> Vec<DVec2> {
        let mut points: Vec<DVec2> = ring
            .iter()
            .map(|[longitude, latitude]| {
                let position = Geodetic::new(*latitude, *longitude, 0.0).to_ecef();
                self.frame.from_ecef(position).truncate()
            })
            .collect();
        if points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        points
    }

    fn add_walls(&mut self, ring: &[DVec2], [bottom, top]: [f64; 2], look: Look) {
        for (index, start) in ring.iter().enumerate() {
            let end = ring[(index + 1) % ring.len()];
            let along = end - *start;
            if along.length() < SHORTEST_WALL_M {
                continue;
            }
            let normal = DVec2::new(along.y, -along.x).normalize().extend(0.0);
            let first = self.corners.len() as u32;
            let length = decimetres(along.length());
            for (point, along_m, height) in [
                (*start, 0, bottom),
                (end, length, bottom),
                (end, length, top),
                (*start, 0, top),
            ] {
                self.corners.push(Corner {
                    facade: [along_m, length, look.facade.height_dm, look.facade.packed()],
                    position: point.extend(height),
                    above_ground: height - look.ground,
                    normal,
                    has_known_height: look.has_known_height,
                    color: look.color,
                });
            }
            self.indices
                .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
        }
    }

    fn add_roof(&mut self, rings: &[Vec<DVec2>], top: f64, look: Look) {
        let points: Vec<[f64; 2]> = rings
            .iter()
            .flatten()
            .map(|point| point.to_array())
            .collect();
        let holes: Vec<u32> = rings
            .iter()
            .scan(0, |count, ring| {
                *count += ring.len() as u32;
                Some(*count)
            })
            .take(rings.len() - 1)
            .collect();
        let mut triangles: Vec<u32> = Vec::new();
        self.earcut.earcut_slice(&points, &holes, &mut triangles);
        let first = self.corners.len() as u32;
        for [a, b, c] in triangles.as_chunks::<3>().0 {
            let [start, middle, end] =
                [a, b, c].map(|index| DVec2::from_array(points[*index as usize]));
            let is_counterclockwise = (middle - start).perp_dot(end - start) > 0.0;
            let (b, c) = if is_counterclockwise { (b, c) } else { (c, b) };
            self.indices.extend([a, b, c].map(|index| first + index));
        }
        self.corners.extend(points.iter().map(|point| Corner {
            position: DVec2::from_array(*point).extend(top),
            facade: [0; 4],
            above_ground: top - look.ground,
            normal: DVec3::Z,
            has_known_height: look.has_known_height,
            color: look.color,
        }));
    }
}

fn spread(rings: Vec<Vec<DVec2>>, distance_m: f64) -> Vec<Vec<DVec2>> {
    let outline = &rings[0];
    let centre = outline.iter().sum::<DVec2>() / outline.len() as f64;
    rings
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|point| *point + (*point - centre).normalize_or_zero() * distance_m)
                .collect()
        })
        .collect()
}

fn decimetres(metres: f64) -> u16 {
    (metres * 10.0).round().clamp(0.0, f64::from(u16::MAX)) as u16
}

fn area(ring: &[DVec2]) -> f64 {
    let twice: f64 = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| a.perp_dot(*b))
        .sum();
    twice.abs() / 2.0
}
