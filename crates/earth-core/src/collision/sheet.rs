use std::collections::HashMap;
use std::sync::OnceLock;

use glam::{DVec2, DVec3};

use crate::buildings::{Building, BuildingDetail, BuildingMesh, StyleBook};
use crate::city_details::{
    Bridge, DetailMesh, DetailPlacement, DetailTile, DetailVertex, EdgeKind, PropKind, PropModel,
    models,
};
use crate::geodesy::{EnuFrame, Geodetic};
use crate::railways::{RailwayMesh, RailwayTile};
use crate::remarkable::{Remarkable, solid_bodies};
use crate::tile::TileId;
use crate::vegetation::{Species, TreeBlock};

use super::pavement::Pavement;

pub(super) const CELL_M: f64 = 8.0;
const CURVE_DIAMETER_M: f64 = 2.0 * 6_371_000.0;
const POST_RADIUS_M: f64 = 0.15;
const TRUNK_RADIUS_M: f64 = 0.25;
const TRUNK_HEIGHT_M: f64 = 3.0;
const PALM_TRUNK_HEIGHT_M: f64 = 8.0;
const SIGN_LENGTH_M: f64 = 12.0;
const STAIRS_GAP_M: f64 = 3.0;
const STAIRS_DROP_M: f64 = 0.1;
const BARRIER_M: f64 = 5.5;
const LOWEST_BARRIER_GROUND_M: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Building,
    Detail,
    Tree,
}

#[derive(Clone, Copy)]
pub(super) struct Corner {
    x: f32,
    y: f32,
    ground: f32,
    above: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Triangle {
    corners: [Corner; 3],
    floor: Corner,
    pub layer: Layer,
    pub is_bridge: bool,
}

pub struct Sheet {
    pub(super) frame: EnuFrame,
    pub(super) triangles: Vec<Triangle>,
    cells: HashMap<(i32, i32), Vec<u32>>,
    pub(super) pavement: Pavement,
    pub(super) ramps: Vec<DVec2>,
    pub(super) top_above: f64,
    pub(super) top_ground: f64,
}

impl Corner {
    pub(super) fn new(at: DVec2, ground: f64, above: f64) -> Self {
        Self {
            x: at.x as f32,
            y: at.y as f32,
            ground: ground as f32,
            above: above as f32,
        }
    }

    pub(super) fn solid(self, exaggeration: f64) -> DVec3 {
        DVec3::new(
            f64::from(self.x),
            f64::from(self.y),
            f64::from(self.ground) * exaggeration + f64::from(self.above),
        )
    }
}

impl Triangle {
    pub(super) fn solid(&self, exaggeration: f64) -> [DVec3; 3] {
        self.corners.map(|corner| corner.solid(exaggeration))
    }

    pub(super) fn floor(&self, exaggeration: f64) -> f64 {
        self.floor.solid(exaggeration).z
    }
}

impl Sheet {
    pub fn new(tile: TileId) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        Self {
            frame,
            triangles: Vec::new(),
            cells: HashMap::new(),
            pavement: Pavement::default(),
            ramps: Vec::new(),
            top_above: 0.0,
            top_ground: 0.0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty() && self.pavement.is_empty()
    }

    pub fn bytes(&self) -> u64 {
        let listed: usize = self.cells.values().map(Vec::len).sum();
        let solids = self.triangles.len() * size_of::<Triangle>() + listed * size_of::<u32>();
        (solids + self.pavement.bytes()) as u64
    }

    pub(super) fn cell(&self, cell: (i32, i32)) -> &[u32] {
        self.cells.get(&cell).map_or(&[], Vec::as_slice)
    }

    fn add(&mut self, triangles: &[[Corner; 3]], layer: Layer, is_bridge: bool) {
        let Some(floor) = triangles
            .iter()
            .flatten()
            .copied()
            .min_by(|a, b| a.solid(1.0).z.total_cmp(&b.solid(1.0).z))
        else {
            return;
        };
        for corners in triangles {
            let index = self.triangles.len() as u32;
            let flat = corners.map(|corner| corner.solid(1.0).truncate());
            let low = flat[0].min(flat[1]).min(flat[2]);
            let high = flat[0].max(flat[1]).max(flat[2]);
            let cell = |value: f64| (value / CELL_M).floor() as i32;
            for column in cell(low.x)..=cell(high.x) {
                for row in cell(low.y)..=cell(high.y) {
                    self.cells.entry((column, row)).or_default().push(index);
                }
            }
            for corner in corners {
                self.top_above = self.top_above.max(f64::from(corner.above));
                self.top_ground = self.top_ground.max(f64::from(corner.ground));
            }
            self.triangles.push(Triangle {
                corners: *corners,
                floor,
                layer,
                is_bridge,
            });
        }
    }

    pub fn add_buildings(
        &mut self,
        tile: TileId,
        buildings: &[Building],
        styles: &StyleBook,
        ground_m: impl Fn(f64, f64) -> f64,
    ) {
        for building in buildings {
            let mesh = BuildingMesh::build(
                tile,
                std::slice::from_ref(building),
                BuildingDetail {
                    has_ornaments: false,
                    is_solid: true,
                    ..BuildingDetail::FULL
                },
                styles,
                &ground_m,
            );
            let scale = |value: i16, reach: f64| f64::from(value) / f64::from(i16::MAX) * reach;
            let corner = |index: u32| {
                let vertex = &mesh.vertices[index as usize];
                let [x, y, z] = vertex.position;
                let above = scale(vertex.above_ground, mesh.reach.z);
                let at = DVec2::new(scale(x, mesh.reach.x), scale(y, mesh.reach.y));
                Corner::new(at, scale(z, mesh.reach.z) - above, above)
            };
            let triangles: Vec<[Corner; 3]> = mesh
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|indices| indices.map(corner))
                .collect();
            self.add(&triangles, Layer::Building, false);
        }
    }

    pub fn add_remarkable(
        &mut self,
        tile: TileId,
        buildings: &[&Remarkable],
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) {
        for body in solid_bodies(tile, buildings, ground_m) {
            let triangles: Vec<[Corner; 3]> = body
                .into_iter()
                .map(|triangle| {
                    triangle.map(|corner| Corner::new(corner.at, corner.ground, corner.above))
                })
                .collect();
            self.add(&triangles, Layer::Building, false);
        }
    }

    pub fn add_details(
        &mut self,
        tile: TileId,
        content: &DetailTile,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) {
        let props = DetailTile {
            bridges: content.bridges.clone(),
            objects: content.objects.clone(),
            nearby_quays: content.every_quay(),
            ..DetailTile::default()
        };
        let placements = DetailMesh::build(tile, &props, ground_m).placements;
        let stairs: Vec<DVec2> = placements
            .iter()
            .filter(|placement| placement.kind == PropKind::WaterStairs)
            .map(at_placement)
            .collect();
        for quay in &content.quays {
            let alone = DetailTile {
                quays: vec![*quay],
                nearby_quays: content.every_quay(),
                ..DetailTile::default()
            };
            let mesh = DetailMesh::build(tile, &alone, ground_m);
            let mut triangles = mesh_triangles(&mesh.vertices, &mesh.indices);
            triangles.retain(|corners| {
                let middle = corners
                    .iter()
                    .map(|corner| corner.solid(1.0).truncate())
                    .sum::<DVec2>()
                    / 3.0;
                stairs.iter().all(|gap| gap.distance(middle) > STAIRS_GAP_M)
            });
            self.add(&triangles, Layer::Detail, false);
        }
        for edge in &content.edges {
            if matches!(
                edge.kind,
                EdgeKind::QuayRail | EdgeKind::SeaWall | EdgeKind::WaterLimit | EdgeKind::RopeFence
            ) {
                self.add_barrier(edge.line, ground_m);
            }
        }
        for bridge in content.bridges.iter().filter(|bridge| bridge.home) {
            self.add_bridge(tile, bridge, ground_m);
        }
        for placement in placements
            .iter()
            .filter(|placement| !is_underfoot(placement.kind))
        {
            self.add_prop(placement);
        }
    }

    pub fn add_railways(
        &mut self,
        tile: TileId,
        layers: &[RailwayTile],
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) {
        let mesh = RailwayMesh::solids(tile, layers, ground_m);
        let corner = |index: u32| {
            let vertex = &mesh.vertices[index as usize];
            let [x, y, z] = vertex.position.map(f64::from);
            let at = DVec2::new(x, y);
            let above = z + at.length_squared() / CURVE_DIAMETER_M;
            Corner::new(at, f64::from(vertex.ground), above)
        };
        for triangle in mesh.indices.as_chunks::<3>().0 {
            self.add(&[triangle.map(corner)], Layer::Detail, false);
        }
    }

    fn add_barrier(&mut self, line: [[f64; 2]; 2], ground_m: &dyn Fn(f64, f64) -> f64) {
        let [a, b] = line.map(|[longitude, latitude]| {
            let spot = Geodetic::new(latitude, longitude, 0.0).to_ecef();
            let at = self.frame.from_ecef(spot).truncate();
            let ground = ground_m(latitude, longitude).max(LOWEST_BARRIER_GROUND_M);
            [0.0, BARRIER_M].map(|above| Corner::new(at, ground, above))
        });
        self.add(
            &[[a[0], b[0], b[1]], [a[0], b[1], a[1]]],
            Layer::Detail,
            false,
        );
    }

    fn add_bridge(&mut self, tile: TileId, bridge: &Bridge, ground_m: &dyn Fn(f64, f64) -> f64) {
        let alone = DetailTile {
            bridges: vec![bridge.clone()],
            ..DetailTile::default()
        };
        let mesh = DetailMesh::build(tile, &alone, ground_m);
        let triangles = mesh_triangles(&mesh.vertices, &mesh.indices);
        self.add(&triangles, Layer::Detail, true);
        for [longitude, latitude] in bridge.axis {
            let end = Geodetic::new(latitude, longitude, 0.0).to_ecef();
            self.ramps.push(self.frame.from_ecef(end).truncate());
        }
    }

    fn add_prop(&mut self, placement: &DetailPlacement) {
        static LIBRARY: OnceLock<PropModel> = OnceLock::new();
        let base = at_placement(placement);
        let ground = f64::from(placement.ground);
        let above = f64::from(placement.position[2]) + base.length_squared() / CURVE_DIAMETER_M;
        let post = match placement.kind {
            PropKind::Lamp => Some(7.0),
            PropKind::Arm | PropKind::TwinArm => Some(9.0),
            PropKind::StopSign | PropKind::GiveWaySign => Some(2.7),
            PropKind::SpeedSign | PropKind::RoadSign => Some(2.7),
            PropKind::SpeedCamera => Some(4.5),
            PropKind::Lantern => Some(4.2),
            PropKind::Globe => Some(4.4),
            PropKind::Petal => Some(10.0),
            PropKind::Floodlight => Some(20.0),
            PropKind::DrumFigure => Some(5.0),
            PropKind::Signal => Some(3.7),
            _ => None,
        };
        if let Some(height) = post {
            self.add_column(
                base,
                ground,
                [above, above + height],
                POST_RADIUS_M,
                Layer::Detail,
            );
            return;
        }
        let library = LIBRARY.get_or_init(models);
        let kind = PropKind::ALL
            .iter()
            .position(|kind| *kind == placement.kind)
            .unwrap_or_default();
        let stretch = if placement.kind == PropKind::RecifeSign && placement.stretch > 0.0 {
            f64::from(placement.stretch) / SIGN_LENGTH_M
        } else {
            1.0
        };
        let drop = if placement.kind == PropKind::WaterStairs {
            STAIRS_DROP_M
        } else {
            0.0
        };
        let (sin, cos) = f64::from(placement.heading).sin_cos();
        let corner = |index: &u32| {
            let [x, y, z] = library.vertices[*index as usize].position.map(f64::from);
            let x = x * stretch;
            let at = base + DVec2::new(cos * x + sin * y, cos * y - sin * x);
            Corner::new(at, ground, above + z - drop)
        };
        let shelter = placement.shelter.then(|| library.shelter.clone());
        for range in std::iter::once(library.ranges[kind].clone()).chain(shelter) {
            let triangles: Vec<[Corner; 3]> = library.indices
                [range.start as usize..range.end as usize]
                .as_chunks::<3>()
                .0
                .iter()
                .map(|indices| indices.each_ref().map(corner))
                .collect();
            self.add(&triangles, Layer::Detail, false);
        }
    }

    pub fn add_column(
        &mut self,
        centre: DVec2,
        ground: f64,
        [bottom, top]: [f64; 2],
        radius: f64,
        layer: Layer,
    ) {
        const SIDES: usize = 6;
        let rim = |side: usize| {
            let angle = side as f64 / SIDES as f64 * std::f64::consts::TAU;
            centre + DVec2::from_angle(angle) * radius
        };
        let mut triangles = Vec::with_capacity(SIDES * 3);
        for side in 0..SIDES {
            let [a, b] = [rim(side), rim(side + 1)];
            let low = |at| Corner::new(at, ground, bottom);
            let high = |at| Corner::new(at, ground, top);
            triangles.push([low(a), low(b), high(b)]);
            triangles.push([low(a), high(b), high(a)]);
            triangles.push([high(centre), high(a), high(b)]);
        }
        self.add(&triangles, layer, false);
    }

    pub fn add_trunks(&mut self, trees: &TreeBlock) {
        let [east, north, up] = [0, 1, 2].map(|axis| trees.reach.to_array()[axis]);
        let scale = |value: i16, reach: f64| f64::from(value) / f64::from(i16::MAX) * reach;
        for tree in &trees.trees {
            let [x, y, z] = tree.position;
            let height = if tree.species == Species::Palm as u8 {
                PALM_TRUNK_HEIGHT_M
            } else {
                TRUNK_HEIGHT_M
            };
            self.add_column(
                DVec2::new(scale(x, east), scale(y, north)),
                scale(z, up),
                [0.0, height],
                TRUNK_RADIUS_M,
                Layer::Tree,
            );
        }
    }
}

fn is_underfoot(kind: PropKind) -> bool {
    matches!(
        kind,
        PropKind::PalmPit
            | PropKind::RockLarge
            | PropKind::RockRound
            | PropKind::RockFlat
            | PropKind::RockSmall
            | PropKind::RockShard
    )
}

fn at_placement(placement: &DetailPlacement) -> DVec2 {
    DVec2::new(
        f64::from(placement.position[0]),
        f64::from(placement.position[1]),
    )
}

pub(super) fn mesh_triangles(vertices: &[DetailVertex], indices: &[u32]) -> Vec<[Corner; 3]> {
    let corner = |index: u32| {
        let vertex = &vertices[index as usize];
        let [x, y, z] = vertex.position.map(f64::from);
        let at = DVec2::new(x, y);
        let above = z + at.length_squared() / CURVE_DIAMETER_M;
        Corner::new(at, f64::from(vertex.ground), above)
    };
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|triangle| triangle.map(corner))
        .collect()
}
