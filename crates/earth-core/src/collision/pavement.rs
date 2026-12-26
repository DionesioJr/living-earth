use std::collections::HashMap;

use glam::{DVec2, DVec3};

use super::geometry::{closest_on_polygon, height_on, is_cap};
use super::sheet::{CELL_M, Corner, Sheet, mesh_triangles};
use super::world::World;
use crate::city_details::{DetailMesh, DetailTile};
use crate::streets::{LONGEST_SIDE, StreetMesh, WIDEST_HALF_WIDTH_M, drawn_lift_m};
use crate::tile::TileId;
use crate::vector_tiles::Street;

const ON_THE_EDGE_M: f64 = 0.01;

#[derive(Default)]
pub(super) struct Pavement {
    triangles: Vec<[Corner; 3]>,
    cells: HashMap<(i32, i32), Vec<u32>>,
}

fn cell_of(value: f64) -> i32 {
    (value / CELL_M).floor() as i32
}

impl Pavement {
    pub(super) fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    pub(super) fn bytes(&self) -> usize {
        let listed: usize = self.cells.values().map(Vec::len).sum();
        self.triangles.len() * size_of::<[Corner; 3]>() + listed * size_of::<u32>()
    }

    fn add(&mut self, triangles: impl IntoIterator<Item = [Corner; 3]>) {
        for corners in triangles {
            let solid = corners.map(|corner| corner.solid(1.0));
            if !is_cap(solid) {
                continue;
            }
            let index = self.triangles.len() as u32;
            let flat = solid.map(DVec3::truncate);
            let low = flat[0].min(flat[1]).min(flat[2]);
            let high = flat[0].max(flat[1]).max(flat[2]);
            for column in cell_of(low.x)..=cell_of(high.x) {
                for row in cell_of(low.y)..=cell_of(high.y) {
                    self.cells.entry((column, row)).or_default().push(index);
                }
            }
            self.triangles.push(corners);
        }
    }

    fn height_at(&self, at: DVec2, exaggeration: f64) -> Option<f64> {
        let listed = self.cells.get(&(cell_of(at.x), cell_of(at.y)))?;
        listed
            .iter()
            .filter_map(|index| {
                let corners = self.triangles[*index as usize].map(|c| c.solid(exaggeration));
                let nearest = closest_on_polygon(at, &corners.map(DVec3::truncate));
                (nearest.distance(at) < ON_THE_EDGE_M).then(|| height_on(corners, nearest))
            })
            .reduce(f64::max)
    }
}

impl Sheet {
    pub fn add_floors(
        &mut self,
        tile: TileId,
        content: &DetailTile,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) {
        let floors = DetailTile {
            floors: content.floors.clone(),
            nearby_quays: content.every_quay(),
            roses: content.roses.clone(),
            ..DetailTile::default()
        };
        let mesh = DetailMesh::build(tile, &floors, ground_m);
        self.pavement
            .add(mesh_triangles(&mesh.vertices, &mesh.indices));
    }

    pub fn add_streets(
        &mut self,
        tile: TileId,
        streets: &[Street],
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) {
        let on_ground: Vec<Street> = streets
            .iter()
            .filter(|street| !street.bridge && !street.tunnel)
            .cloned()
            .collect();
        let mesh = StreetMesh::build(tile, &on_ground, 0, ground_m);
        let whole = f64::from(i16::MAX);
        let corner = |index: u32| {
            let vertex = &mesh.vertices[index as usize];
            let [x, y, height] = vertex.position.map(|value| f64::from(value) / whole);
            let half_width = f64::from(vertex.half_width) / whole * WIDEST_HALF_WIDTH_M;
            let side = DVec2::from(vertex.side.map(f64::from)) / f64::from(i8::MAX);
            let at =
                DVec2::new(x * mesh.reach.x, y * mesh.reach.y) + side * LONGEST_SIDE * half_width;
            Corner::new(at, height * mesh.reach.z, drawn_lift_m(vertex.draw_order))
        };
        self.pavement.add(
            mesh.indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|triangle| triangle.map(corner)),
        );
    }
}

impl World {
    pub fn pavement(&self, at: DVec2) -> Option<f64> {
        self.sheets()
            .filter_map(|(sheet, offset)| sheet.pavement.height_at(at + *offset, self.exaggeration))
            .reduce(f64::max)
    }
}
