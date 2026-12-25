use bytemuck::{Pod, Zeroable};
use earcut::Earcut;
use glam::{DVec2, DVec3};

use super::outline::{enclosing_rectangle, simplified};
use super::roofs::{self, CLAY, RoofShape, SLATE};
use super::{Building, FOUNDATION_M, Facade, SurfaceColor, UNKNOWN_HEIGHT_M};
use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;
use crate::vector_tiles::LongitudeLatitude;

const SHORTEST_WALL_M: f64 = 0.01;
const OVERLAP_STEP_M: f64 = 0.012;
const DOME_STEPS: u32 = 4;
const DOME_SIDES: u32 = 12;
const DOME_SHARE: f64 = 0.95;
const DOME_HEIGHT: f64 = 1.3;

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
        let turret = (building.is_historic && building.clearance_m.is_none() && shape.len() == 1)
            .then(|| roofs::turret(&shape[0], height))
            .flatten();
        if let Some((centre, radius)) = turret {
            self.add_walls(&shape[0], [bottom, top], look(building.facade));
            let slate = building.roof.unwrap_or(SurfaceColor(SLATE));
            self.add_roof(&shape, top, look(Some(slate)));
            self.add_dome(centre, radius, top, look(Some(slate)));
            return;
        }
        let pitched = (building.is_historic
            && building.clearance_m.is_none()
            && roofs::suits(area(outline), height, shape.len()))
        .then(|| roofs::shape(&shape[0], facade.seed.is_multiple_of(3)))
        .flatten();
        let Some(pitched) = pitched else {
            for ring in &shape {
                self.add_walls(ring, [bottom, top], look(building.facade));
            }
            self.add_roof(&shape, top, look(building.roof));
            return;
        };
        let clay = building
            .roof
            .unwrap_or(SurfaceColor(CLAY[(facade.seed >> 4) as usize % CLAY.len()]));
        match pitched {
            RoofShape::Pitched {
                corners,
                ridge,
                rise_m,
            } => {
                self.add_walls(&corners, [bottom, top], look(building.facade));
                self.add_pitched(
                    corners,
                    ridge,
                    [top, top + rise_m],
                    look(building.facade),
                    look(Some(clay)),
                );
            }
            RoofShape::Inset { inner, rise_m } => {
                self.add_walls(&shape[0], [bottom, top], look(building.facade));
                let count = inner.len();
                for index in 0..count {
                    let next = (index + 1) % count;
                    let slope = [
                        shape[0][index].extend(top),
                        shape[0][next].extend(top),
                        inner[next].extend(top + rise_m),
                        inner[index].extend(top + rise_m),
                    ];
                    self.add_face(&slope, slope[0], look(Some(clay)), [0; 4]);
                }
                self.add_roof(&[inner], top + rise_m, look(Some(clay)));
            }
        }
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

    fn add_dome(&mut self, centre: DVec2, radius: f64, base: f64, look: Look) {
        let level = |step: u32| {
            let angle = f64::from(step) / f64::from(DOME_STEPS) * std::f64::consts::FRAC_PI_2;
            let narrowed = radius * DOME_SHARE * angle.cos();
            (
                narrowed,
                base + radius * DOME_SHARE * DOME_HEIGHT * angle.sin(),
            )
        };
        let inside = centre.extend(base);
        for step in 0..DOME_STEPS {
            let [(low, floor), (high, ceiling)] = [level(step), level(step + 1)];
            for side in 0..DOME_SIDES {
                let around = |side: u32| {
                    DVec2::from_angle(
                        f64::from(side) / f64::from(DOME_SIDES) * std::f64::consts::TAU,
                    )
                };
                let [from, to] = [around(side), around(side + 1)];
                let face = [
                    (centre + from * low).extend(floor),
                    (centre + to * low).extend(floor),
                    (centre + to * high).extend(ceiling),
                    (centre + from * high).extend(ceiling),
                ];
                self.add_face(&face, inside, look, [0; 4]);
            }
        }
    }

    fn add_pitched(
        &mut self,
        [a, b, c, d]: [DVec2; 4],
        [near, far]: [DVec2; 2],
        [eave, crest]: [f64; 2],
        wall: Look,
        roof: Look,
    ) {
        let [low_a, low_b, low_c, low_d] = [a, b, c, d].map(|point| point.extend(eave));
        let [near_top, far_top] = [near, far].map(|point| point.extend(crest));
        let inside = ((near + far) / 2.0).extend(eave);
        let is_hipped = near.distance((a + d) / 2.0) > SHORTEST_WALL_M;
        let (end_look, facade) = if is_hipped {
            (roof, [0; 4])
        } else {
            let height = wall.facade.height_dm;
            (
                wall,
                [0, decimetres(a.distance(d)), height, wall.facade.packed()],
            )
        };
        self.add_face(&[low_a, low_b, far_top, near_top], inside, roof, [0; 4]);
        self.add_face(&[low_c, low_d, near_top, far_top], inside, roof, [0; 4]);
        self.add_face(&[low_b, low_c, far_top], inside, end_look, facade);
        self.add_face(&[low_d, low_a, near_top], inside, end_look, facade);
    }

    fn add_face(&mut self, points: &[DVec3], inside: DVec3, look: Look, facade: [u16; 4]) {
        let mut normal = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalize_or_zero();
        let centre = points.iter().sum::<DVec3>() / points.len() as f64;
        let is_reversed = if normal.z.abs() > 1e-6 {
            normal.z < 0.0
        } else {
            normal.dot(centre - inside) < 0.0
        };
        if is_reversed {
            normal = -normal;
        }
        let first = self.corners.len() as u32;
        for point in points {
            self.corners.push(Corner {
                position: *point,
                above_ground: point.z - look.ground,
                normal,
                has_known_height: look.has_known_height,
                color: look.color,
                facade,
            });
        }
        for index in 1..points.len() as u32 - 1 {
            let order = if is_reversed {
                [0, index + 1, index]
            } else {
                [0, index, index + 1]
            };
            self.indices.extend(order.map(|corner| first + corner));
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
