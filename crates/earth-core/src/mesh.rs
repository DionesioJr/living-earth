use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use half::f16;

use crate::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M};
use crate::lod::TileDetail;
use crate::terrain::{Heightfield, TerrainStore};
use crate::tile::{TILE_CELLS, TILE_SAMPLES, TileId};

const ROW_STRIDES: [usize; 6] = [1, 2, 4, 8, 16, 32];
const MAX_COLUMN_STRIDE: usize = 64;
const QUANTIZED_ONE: f64 = i16::MAX as f64;
const MIN_SKIRT_M: f64 = 400.0;
const INDEX_BAND_COLUMNS: usize = 16;
const LAST: i32 = TILE_CELLS as i32;
const MAX_LONGITUDE_STRIDE: f64 = 128.0;
pub const VERTEX_COUNT: usize = TILE_SAMPLES * TILE_SAMPLES + 4 * TILE_SAMPLES;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GroundVertex {
    pub position: [i16; 3],
    pub reserved: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SurfaceTexel {
    pub east_slope: f16,
    pub north_slope: f16,
    pub height: f16,
    pub height_remainder: f16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GridStride {
    pub columns: usize,
    pub rows: usize,
}

pub struct TerrainMesh {
    pub center: DVec3,
    pub axes: [DVec3; 3],
    pub skirt_m: f64,
    pub detail: TileDetail,
    pub surface: Vec<SurfaceTexel>,
}

pub struct GroundGrid {
    pub reach: DVec3,
    pub vertices: Vec<GroundVertex>,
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
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let cell_radians = (bounds.size / TILE_CELLS as f64).to_radians();
        let cell_m = cell_radians * SEMI_MAJOR_AXIS_M;
        let mut surface = Vec::with_capacity(TILE_SAMPLES * TILE_SAMPLES);

        for row in 0..=LAST {
            let latitude = bounds.latitude(f64::from(row) / TILE_CELLS as f64);
            let cos_latitude = latitude.to_radians().cos().max(1e-9);
            let stride = (1.0 / cos_latitude)
                .round()
                .clamp(1.0, MAX_LONGITUDE_STRIDE) as i32;
            for column in 0..=LAST {
                let height = |c, r| surroundings.height(field, c, r);
                let (west, east) = (column - stride, column + stride);
                let east_run = f64::from(east - west) * cell_m * cos_latitude;
                let east_slope = (height(east, row) - height(west, row)) / east_run.max(cell_m);
                let north_slope =
                    (height(column, row - 1) - height(column, row + 1)) / (2.0 * cell_m);
                let elevation = field.at(column as usize, row as usize);
                let rounded = f16::from_f32(elevation);
                surface.push(SurfaceTexel {
                    east_slope: f16::from_f64(east_slope),
                    north_slope: f16::from_f64(north_slope),
                    height: rounded,
                    height_remainder: f16::from_f32(elevation - rounded.to_f32()),
                });
            }
        }
        Self {
            center: frame.origin,
            axes: [frame.east, frame.north, frame.up],
            skirt_m: cell_m.max(MIN_SKIRT_M),
            detail: TileDetail::new(tile, field),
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

impl GroundGrid {
    pub fn build(tile: TileId) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let fraction = |index: usize| index as f64 / TILE_CELLS as f64;
        let positions: Vec<DVec3> = (0..TILE_SAMPLES * TILE_SAMPLES)
            .map(|index| {
                let latitude = bounds.latitude(fraction(index / TILE_SAMPLES));
                let longitude = bounds.longitude(fraction(index % TILE_SAMPLES));
                frame.from_ecef(Geodetic::new(latitude, longitude, 0.0).to_ecef())
            })
            .collect();
        let reach = positions
            .iter()
            .fold(DVec3::ONE, |reach, position| reach.max(position.abs()));
        let mut vertices: Vec<GroundVertex> = Vec::with_capacity(VERTEX_COUNT);
        vertices.extend(positions.iter().map(|position| {
            GroundVertex {
                position: (*position / reach)
                    .to_array()
                    .map(|value| (value * QUANTIZED_ONE).round() as i16),
                reserved: 0,
            }
        }));
        for source in skirt_sources() {
            vertices.push(vertices[source as usize]);
        }
        Self { reach, vertices }
    }
}

impl GridStride {
    pub const FULL: Self = Self {
        columns: 1,
        rows: 1,
    };

    pub fn choices(tile: TileId) -> Vec<Self> {
        let narrowing =
            (1.0 / tile.bounds().widest_parallel()).clamp(1.0, MAX_COLUMN_STRIDE as f64) as usize;
        let narrowing = 1 << narrowing.ilog2();
        let mut choices = vec![Self::FULL];
        choices.extend(ROW_STRIDES.map(|rows| Self {
            columns: (rows * narrowing).min(MAX_COLUMN_STRIDE),
            rows,
        }));
        choices.dedup();
        choices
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

    fn vertex_world(mesh: &TerrainMesh, grid: &GroundGrid, column: usize, row: usize) -> DVec3 {
        let vertex = grid.vertices[row * TILE_SAMPLES + column];
        let local = DVec3::from_array(vertex.position.map(f64::from)) / QUANTIZED_ONE * grid.reach;
        mesh.center + mesh.axes[0] * local.x + mesh.axes[1] * local.y + mesh.axes[2] * local.z
    }

    fn vertex_height(mesh: &TerrainMesh, column: usize, row: usize) -> f32 {
        let texel = mesh.surface[row * TILE_SAMPLES + column];
        texel.height.to_f32() + texel.height_remainder.to_f32()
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
        let grid = GroundGrid::build(tile);
        for row in 0..TILE_SAMPLES {
            let left = vertex_world(&a, &grid, 256, row);
            let gap = left.distance(vertex_world(&b, &grid, 0, row));
            let cell_m = 22.5_f64.to_radians() * SEMI_MAJOR_AXIS_M / TILE_CELLS as f64;
            assert!(gap < cell_m * 0.02, "{gap}");
            assert_eq!(vertex_height(&a, 256, row), vertex_height(&b, 0, row));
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
                    .as_chunks::<3>()
                    .0
                    .iter()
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
        let tile = TileId::new(7, 0, 0);
        let mesh = TerrainMesh::build(tile, &field, &Surroundings::default());
        assert_eq!(GroundGrid::build(tile).vertices.len(), VERTEX_COUNT);
        assert!(mesh.center.is_finite() && mesh.axes.iter().all(|axis| axis.is_finite()));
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
    fn choices_start_with_every_sample_and_merge_columns_near_the_poles() {
        let equator = GridStride::choices(TileId::new(7, 3, 64));
        let pole = GridStride::choices(TileId::new(7, 3, 0));
        assert_eq!(equator[..2], [GridStride::FULL, stride(2, 2)]);
        assert_eq!(equator.last(), Some(&stride(32, 32)));
        assert_eq!(pole[..2], [GridStride::FULL, stride(32, 1)]);
    }

    #[test]
    fn compact_vertices_stay_close_to_the_measured_positions() {
        for (level, latitude, longitude) in [(12, -8.05, -34.9), (7, 27.988, 86.925)] {
            let tile = TileId::containing(level, latitude, longitude);
            let field = Heightfield::from_fn(|column, row| (column * 7 + row * 13) as f32 % 8000.0);
            let mesh = TerrainMesh::build(tile, &field, &Surroundings::default());
            let same_row = TileId::new(level, tile.x / 2, tile.y);
            let grid = GroundGrid::build(same_row);
            let bounds = tile.bounds();
            let cell_m = (bounds.size / TILE_CELLS as f64).to_radians() * SEMI_MAJOR_AXIS_M;
            for (column, row) in [(0, 0), (256, 0), (13, 200), (128, 128), (256, 256)] {
                let exact = Geodetic::new(
                    bounds.latitude(row as f64 / 256.0),
                    bounds.longitude(column as f64 / 256.0),
                    0.0,
                );
                let gap = vertex_world(&mesh, &grid, column, row) - exact.to_ecef();
                assert!(gap.length() < cell_m * 0.01);
                assert!(gap.dot(exact.up()).abs() < 0.1);
                assert_eq!(vertex_height(&mesh, column, row), field.at(column, row));
            }
        }
    }

    #[test]
    fn simplification_error_reports_typical_and_peak_differences() {
        let plane = Heightfield::from_fn(|column, row| column as f32 * 2.0 - row as f32);
        assert!(plane.simplification_error(32, 32).1 < 1e-3);
        let peak = Heightfield::from_fn(
            |column, row| {
                if (column, row) == (3, 5) { 80.0 } else { 0.0 }
            },
        );
        assert_eq!(peak.simplification_error(1, 1), (0.0, 0.0));
        assert_eq!(peak.simplification_error(2, 2), (80.0 / 256.0, 80.0));
        assert_eq!(peak.simplification_error(32, 32).1, 80.0);
    }

    #[test]
    fn surface_triangles_face_outward() {
        let field = Heightfield::flat();
        let tile = TileId::new(3, 4, 2);
        let mesh = TerrainMesh::build(tile, &field, &Surroundings::default());
        let grid = GroundGrid::build(tile);
        let [a, b, c] = [0, 1, 2].map(|i| {
            let index = TerrainMesh::indices(GridStride::FULL)[i] as usize;
            vertex_world(&mesh, &grid, index % TILE_SAMPLES, index / TILE_SAMPLES)
        });
        assert!((b - a).cross(c - a).dot(mesh.center) > 0.0);
    }
}
