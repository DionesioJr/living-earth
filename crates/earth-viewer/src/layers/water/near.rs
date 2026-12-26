use std::f64::consts::TAU;

use bytemuck::{Pod, Zeroable};
use earth_core::geodesy::Geodetic;
use earth_core::lod::DrawTile;
use wgpu::util::DeviceExt;

use super::region::metres_per_degree;
use crate::layers::tiles::TileMesh;
use crate::renderer::Gpu;

pub const RADIUS_M: f64 = 180.0;
const SEGMENTS: u32 = 256;
const RINGS: u32 = 128;
const INNERMOST_M: f64 = 0.7;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Placement {
    tile: [f32; 4],
}

pub struct NearWater {
    ring: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    placements: Option<wgpu::Buffer>,
    tiles: Vec<usize>,
}

fn ring_points() -> Vec<[f32; 2]> {
    (0..=RINGS)
        .flat_map(|ring| {
            let radius = if ring == 0 {
                0.0
            } else {
                let along = f64::from(ring - 1) / f64::from(RINGS - 1);
                INNERMOST_M * (RADIUS_M / INNERMOST_M).powf(along) / RADIUS_M
            };
            (0..=SEGMENTS).map(move |segment| {
                let angle = TAU * f64::from(segment) / f64::from(SEGMENTS);
                [radius as f32, angle as f32]
            })
        })
        .collect()
}

fn ring_indices() -> Vec<u32> {
    let row = SEGMENTS + 1;
    (0..RINGS)
        .flat_map(|ring| {
            (0..SEGMENTS).flat_map(move |segment| {
                let inner = ring * row + segment;
                let outer = inner + row;
                [inner, outer, inner + 1, inner + 1, outer, outer + 1]
            })
        })
        .collect()
}

fn placement(eye: Geodetic, drawn: &DrawTile) -> Option<Placement> {
    let bounds = drawn.id.bounds();
    let (east, north) = metres_per_degree(eye.latitude_deg);
    let west_m = (bounds.west - eye.longitude_deg) * east;
    let north_m = (bounds.north - eye.latitude_deg) * north;
    let (width, height) = (bounds.size * east, bounds.size * north);
    let across = 0.0_f64.clamp(west_m, west_m + width);
    let along = 0.0_f64.clamp(north_m - height, north_m);
    (across.hypot(along) < RADIUS_M).then(|| Placement {
        tile: [
            (-west_m / width) as f32,
            (north_m / height) as f32,
            (1.0 / width) as f32,
            (1.0 / height) as f32,
        ],
    })
}

impl NearWater {
    pub fn new(gpu: &Gpu) -> Self {
        let indices = ring_indices();
        let buffer = |contents: &[u8], usage| {
            gpu.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("near water"),
                    contents,
                    usage,
                })
        };
        Self {
            ring: buffer(
                bytemuck::cast_slice(&ring_points()),
                wgpu::BufferUsages::VERTEX,
            ),
            index_count: indices.len() as u32,
            indices: buffer(bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
            placements: None,
            tiles: Vec::new(),
        }
    }

    pub fn place(&mut self, gpu: &Gpu, eye: Option<Geodetic>, tiles: &[(&TileMesh, DrawTile)]) {
        self.tiles.clear();
        let mut placements = Vec::new();
        if let Some(eye) = eye {
            for (index, (mesh, drawn)) in tiles.iter().enumerate() {
                if let Some(found) = placement(eye, drawn).filter(|_| mesh.has_ocean()) {
                    self.tiles.push(index);
                    placements.push(found);
                }
            }
        }
        self.placements = (!placements.is_empty()).then(|| gpu.vertex_buffer(&placements));
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass, tiles: &[(&TileMesh, DrawTile)]) {
        let Some(placements) = &self.placements else {
            return;
        };
        pass.set_vertex_buffer(0, self.ring.slice(..));
        pass.set_vertex_buffer(1, placements.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (instance, index) in (0_u32..).zip(&self.tiles) {
            pass.set_bind_group(1, tiles[*index].0.surface(), &[]);
            pass.draw_indexed(0..self.index_count, 0, instance..instance + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use earth_core::mesh::GridStride;
    use earth_core::tile::TileId;

    use super::*;

    #[test]
    fn rings_reach_the_radius_and_every_index_exists() {
        let points = ring_points();
        assert_eq!(points.last().unwrap()[0], 1.0);
        assert!(points.windows(2).all(|pair| pair[1][0] >= pair[0][0]));
        assert!(
            ring_indices()
                .iter()
                .all(|index| (*index as usize) < points.len())
        );
    }

    #[test]
    fn only_tiles_around_the_eye_are_covered() {
        let eye = Geodetic::new(-8.063, -34.87, 20.0);
        let drawn = |id| DrawTile {
            id,
            stride: GridStride::FULL,
            sea_stride: GridStride::FULL,
            tolerance_m: 0.0,
        };
        let here = TileId::containing(12, eye.latitude_deg, eye.longitude_deg);
        let found = placement(eye, &drawn(here)).unwrap().tile;
        assert!((0.0..=1.0).contains(&found[0]) && (0.0..=1.0).contains(&found[1]));
        let far = TileId::containing(12, -8.3, -34.87);
        assert!(placement(eye, &drawn(far)).is_none());
    }
}
