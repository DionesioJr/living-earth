use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use half::f16;

use crate::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M};
use crate::terrain::{Heightfield, TerrainStore};
use crate::tile::{TILE_CELLS, TILE_SAMPLES, TileId};

const TRIANGLE_PIXELS: f64 = 3.0;
const MIN_SKIRT_M: f64 = 400.0;
const INDEX_BAND_COLUMNS: usize = 16;
const LAST: i32 = TILE_CELLS as i32;
const MAX_LONGITUDE_STRIDE: f64 = 128.0;
pub const VERTEX_COUNT: usize = TILE_SAMPLES * TILE_SAMPLES + 4 * TILE_SAMPLES;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TerrainVertex {
    pub position: [f32; 3],
    pub height: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SurfaceTexel {
    pub east_slope: f16,
    pub north_slope: f16,
    pub height: f16,
    pub reserved: f16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GridStride {
    pub columns: usize,
    pub rows: usize,
}

pub struct TerrainMesh {
    pub center: DVec3,
    pub skirt_m: f64,
    pub has_ocean: bool,
    pub vertices: Vec<TerrainVertex>,
    pub surface: Vec<SurfaceTexel>,
}

#[derive(Default)]
pub struct Surroundings {
    north: Option<Arc<Heightfield>>,
    south: Option<Arc<Heightfield>>,
    west: Option<Arc<Heightfield>>,
    east: Option<Arc<Heightfield>>,
}

impl Surroundings {
    pub fn from_store(store: &TerrainStore, tile: TileId) -> Self {
        let neighbor = |east, south| {
            tile.neighbor(east, south)
                .and_then(|id| store.read(id).ok().flatten())
        };
        Self {
            north: neighbor(0, -1),
            south: neighbor(0, 1),
            west: neighbor(-1, 0),
            east: neighbor(1, 0),
        }
    }

    fn height(&self, field: &Heightfield, column: i32, row: i32) -> f64 {
        let at = |source: &Heightfield, column: i32, row: i32| {
            f64::from(source.at(column as usize, row as usize))
        };
        let (nearest_column, nearest_row) = (column.clamp(0, LAST), row.clamp(0, LAST));
        if (column, row) == (nearest_column, nearest_row) {
            return at(field, column, row);
        }
        let (neighbor, inside_column, inside_row) = if row < 0 {
            (&self.north, column, row + LAST)
        } else if row > LAST {
            (&self.south, column, row - LAST)
        } else if column < 0 {
            (&self.west, column + LAST, row)
        } else {
            (&self.east, column - LAST, row)
        };
        match neighbor {
            Some(neighbor) => at(neighbor, inside_column, inside_row),
            None => {
                2.0 * at(field, nearest_column, nearest_row)
                    - at(field, 2 * nearest_column - column, 2 * nearest_row - row)
            }
        }
    }
}

impl TerrainMesh {
    pub fn build(tile: TileId, field: &Heightfield, surroundings: &Surroundings) -> Self {
        let bounds = tile.bounds();
        let center = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).to_ecef();
        let cell_radians = (bounds.size / TILE_CELLS as f64).to_radians();
        let cell_m = cell_radians * SEMI_MAJOR_AXIS_M;
        let mut vertices = Vec::with_capacity(VERTEX_COUNT);
        let mut surface = Vec::with_capacity(TILE_SAMPLES * TILE_SAMPLES);

        for row in 0..=LAST {
            let latitude = bounds.latitude(f64::from(row) / TILE_CELLS as f64);
            let cos_latitude = latitude.to_radians().cos().max(1e-9);
            let stride = (1.0 / cos_latitude)
                .round()
                .clamp(1.0, MAX_LONGITUDE_STRIDE) as i32;
            for column in 0..=LAST {
                let height = |c, r| surroundings.height(field, c, r);
                let ground = Geodetic::new(
                    latitude,
                    bounds.longitude(f64::from(column) / TILE_CELLS as f64),
                    0.0,
                );
                let (west, east) = (column - stride, column + stride);
                let east_run = f64::from(east - west) * cell_m * cos_latitude;
                let east_slope = (height(east, row) - height(west, row)) / east_run.max(cell_m);
                let north_slope =
                    (height(column, row - 1) - height(column, row + 1)) / (2.0 * cell_m);
                let elevation = field.at(column as usize, row as usize);
                vertices.push(TerrainVertex {
                    position: (ground.to_ecef() - center).as_vec3().to_array(),
                    height: elevation,
                });
                surface.push(SurfaceTexel {
                    east_slope: f16::from_f64(east_slope),
                    north_slope: f16::from_f64(north_slope),
                    height: f16::from_f32(elevation),
                    reserved: f16::ZERO,
                });
            }
        }
        for source in skirt_sources() {
            vertices.push(vertices[source as usize]);
        }
        Self {
            center,
            skirt_m: cell_m.max(MIN_SKIRT_M),
            has_ocean: field.has_ocean(),
            vertices,
            surface,
        }
    }

    pub fn surface_index_count(stride: GridStride) -> usize {
        TILE_CELLS / stride.columns * (TILE_CELLS / stride.rows) * 6
    }

    pub fn indices(stride: GridStride) -> Vec<u32> {
        let samples = TILE_SAMPLES as u32;
        let cells = TILE_CELLS as u32;
        let mut indices = Vec::new();
        let columns: Vec<u32> = (0..cells).step_by(stride.columns).collect();
        for band in columns.chunks(INDEX_BAND_COLUMNS) {
            for row in (0..cells).step_by(stride.rows) {
                for column in band {
                    let a = row * samples + column;
                    let b = a + stride.columns as u32;
                    let below = samples * stride.rows as u32;
                    let (c, d) = (a + below, b + below);
                    indices.extend([a, c, b, b, c, d]);
                }
            }
        }
        let sources: Vec<u32> = skirt_sources().collect();
        let first_skirt = samples * samples;
        for side in 0..4 {
            let step = if side < 2 {
                stride.columns
            } else {
                stride.rows
            };
            for start in (0..cells).step_by(step) {
                let index = side * samples + start;
                let next = index + step as u32;
                let (a, b) = (sources[index as usize], sources[next as usize]);
                let (c, d) = (first_skirt + index, first_skirt + next);
                indices.extend([a, c, b, b, c, d, a, b, c, b, d, c]);
            }
        }
        indices
    }
}

impl GridStride {
    pub const FULL: Self = Self {
        columns: 1,
        rows: 1,
    };

    pub fn for_cell(tile: TileId, cell_pixels: f64) -> Self {
        let stride = |pixels: f64, limit: usize| {
            let cells = (TRIANGLE_PIXELS / pixels).clamp(1.0, limit as f64) as usize;
            1 << cells.ilog2()
        };
        Self {
            columns: stride(cell_pixels * tile.bounds().widest_parallel(), 64),
            rows: stride(cell_pixels, 8),
        }
    }
}

fn skirt_sources() -> impl Iterator<Item = u32> {
    let samples = TILE_SAMPLES as u32;
    let last = TILE_CELLS as u32;
    (0..samples)
        .chain((0..samples).map(move |i| last * samples + i))
        .chain((0..samples).map(move |i| i * samples))
        .chain((0..samples).map(move |i| i * samples + last))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::tests::Fixture;

    fn slopes(mesh: &TerrainMesh, column: usize, row: usize) -> glam::Vec2 {
        let texel = mesh.surface[row * TILE_SAMPLES + column];
        glam::Vec2::new(texel.east_slope.to_f32(), texel.north_slope.to_f32())
    }

    fn stride(columns: usize, rows: usize) -> GridStride {
        GridStride { columns, rows }
    }

    fn vertex_world(mesh: &TerrainMesh, column: usize, row: usize) -> DVec3 {
        let vertex = mesh.vertices[row * TILE_SAMPLES + column];
        mesh.center + glam::Vec3::from(vertex.position).as_dvec3()
    }

    #[test]
    fn neighbor_meshes_meet_with_matching_shading() {
        let fixture = Fixture::new(3);
        let tile = TileId::new(3, 15, 3);
        let east = tile.neighbor(1, 0).unwrap();
        let relief = |lat: f64, lon: f64| {
            ((lat * 3.0).to_radians().sin() * 900.0 + (lon * 4.0).to_radians().cos() * 700.0) as i16
        };
        for id in [tile, east] {
            fixture.write(id, relief);
        }
        let store = fixture.store();
        let [a, b] = [tile, east].map(|id| {
            let field = store.load(id).heightfield;
            TerrainMesh::build(id, &field, &Surroundings::from_store(&store, id))
        });
        for row in 0..TILE_SAMPLES {
            assert!((vertex_world(&a, 256, row) - vertex_world(&b, 0, row)).length() < 1.0);
            let left = a.vertices[row * TILE_SAMPLES + 256];
            let right = b.vertices[row * TILE_SAMPLES];
            assert_eq!(left.height, right.height);
            let difference = slopes(&a, 256, row) - slopes(&b, 0, row);
            assert!(difference.length() < 3e-4);
        }
    }

    #[test]
    fn neighbor_shading_matches_where_columns_are_merged() {
        let fixture = Fixture::new(3);
        let relief = |lat: f64, lon: f64| {
            ((lat * 3.0).to_radians().sin() * 900.0
                + (lon * 4.0 + 20.0).to_radians().sin() * 2000.0) as i16
        };
        let tile = TileId::new(3, 15, 0);
        let east = tile.neighbor(1, 0).unwrap();
        for id in [tile, east] {
            fixture.write(id, relief);
        }
        let store = fixture.store();
        let [a, b] = [tile, east].map(|id| {
            let field = store.load(id).heightfield;
            TerrainMesh::build(id, &field, &Surroundings::from_store(&store, id))
        });
        for row in 1..TILE_SAMPLES {
            let left = slopes(&a, 256, row);
            let right = slopes(&b, 0, row);
            let difference = left - right;
            assert!(difference.length() < 3e-4, "{row}: {left:?} {right:?}");
        }
    }

    #[test]
    fn skirts_hang_from_every_surface_edge() {
        for stride in [stride(1, 1), stride(2, 1), stride(32, 4)] {
            let indices = TerrainMesh::indices(stride);
            let count = TerrainMesh::surface_index_count(stride);
            let (surface, skirts) = indices.split_at(count);
            let samples = TILE_SAMPLES as u32;
            let on_top = |index: u32| index < samples;
            let edges = |triangles: &[u32]| -> std::collections::HashSet<(u32, u32)> {
                triangles
                    .chunks_exact(3)
                    .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
                    .filter(|(a, b)| on_top(*a) && on_top(*b))
                    .map(|(a, b)| (a.min(b), a.max(b)))
                    .collect()
            };
            assert_eq!(edges(surface), edges(skirts), "{stride:?}");
        }
    }

    #[test]
    fn polar_mesh_is_finite_and_indices_are_in_range() {
        let field = Heightfield::from_fn(|column, _| (column % 3) as f32);
        let mesh = TerrainMesh::build(TileId::new(7, 0, 0), &field, &Surroundings::default());
        assert_eq!(mesh.vertices.len(), VERTEX_COUNT);
        assert!(
            mesh.vertices
                .iter()
                .all(|v| v.position.iter().all(|value| value.is_finite()))
        );
        assert!((0..TILE_SAMPLES).all(|row| slopes(&mesh, 7, row).length() < 0.01));
        for stride in [stride(1, 1), stride(2, 1), stride(64, 8)] {
            assert!(
                TerrainMesh::indices(stride)
                    .iter()
                    .all(|i| (*i as usize) < VERTEX_COUNT)
            );
        }
    }

    #[test]
    fn merges_only_cells_smaller_than_a_triangle_on_screen() {
        let equator = TileId::new(7, 3, 64);
        let pole = TileId::new(7, 3, 0);
        assert_eq!(GridStride::for_cell(equator, 20.0), GridStride::FULL);
        assert_eq!(GridStride::for_cell(equator, 1.4), stride(2, 2));
        assert_eq!(GridStride::for_cell(equator, 0.74), stride(4, 4));
        assert_eq!(GridStride::for_cell(pole, 3.0), stride(32, 1));
    }

    #[test]
    fn surface_triangles_face_outward() {
        let field = Heightfield::flat();
        let mesh = TerrainMesh::build(TileId::new(3, 4, 2), &field, &Surroundings::default());
        let [a, b, c] = [0, 1, 2].map(|i| {
            glam::Vec3::from(
                mesh.vertices[TerrainMesh::indices(GridStride::FULL)[i] as usize].position,
            )
        });
        assert!((b - a).cross(c - a).as_dvec3().dot(mesh.center) > 0.0);
    }
}
