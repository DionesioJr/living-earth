use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use earth_core::ground_cover::GroundCoverImage;
use earth_core::lod::DrawTile;
use earth_core::mesh::{
    GridStride, GroundGrid, GroundVertex, SurfaceTexel, TerrainMesh, VERTEX_COUNT,
};
use earth_core::tile::{TILE_SAMPLES, TileId};
use earth_core::water_layer::WaterImage;
use glam::{DVec3, Vec3};
use wgpu::util::DeviceExt;

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;

const TIDAL_TOP_M: f64 = 4.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TileInstance {
    offset: Vec3,
    skirt: f32,
    center: Vec3,
    has_relief: f32,
    east: Vec3,
    north: Vec3,
    up: Vec3,
}

#[derive(Clone)]
pub struct GroundBuffer {
    vertices: wgpu::Buffer,
    reach: DVec3,
}

pub struct TileMesh {
    surface: wgpu::BindGroup,
    ground: GroundBuffer,
    center: DVec3,
    axes: [Vec3; 3],
    skirt_m: f64,
    has_relief: bool,
    has_ocean: bool,
}

type Grid = (wgpu::Buffer, u32);

pub struct TileGrids {
    grids: HashMap<GridStride, Grid>,
}

pub struct TileBatch<'a> {
    grids: &'a HashMap<GridStride, Grid>,
    tiles: &'a [(&'a TileMesh, DrawTile)],
    instances: Option<wgpu::Buffer>,
}

impl TileMesh {
    pub const BYTES: usize =
        TILE_SAMPLES * TILE_SAMPLES * (size_of::<SurfaceTexel>() + size_of::<i16>());

    pub fn has_ocean(&self) -> bool {
        self.has_ocean
    }

    pub fn surface(&self) -> &wgpu::BindGroup {
        &self.surface
    }

    pub fn bounding_sphere(&self) -> (DVec3, f64) {
        let radius = self
            .axes
            .map(|axis| axis.length_squared())
            .iter()
            .sum::<f32>();
        (self.center, f64::from(radius.sqrt()))
    }
}

impl Gpu {
    pub fn upload_ground(&self, grid: &GroundGrid) -> GroundBuffer {
        GroundBuffer {
            vertices: self.vertex_buffer(&grid.vertices),
            reach: grid.reach,
        }
    }

    pub fn upload(
        &self,
        mesh: &TerrainMesh,
        water: &WaterImage,
        cover: Option<&GroundCoverImage>,
        ground: GroundBuffer,
        has_relief: bool,
    ) -> TileMesh {
        let [east, north, up] = mesh.axes;
        let reach = ground.reach;
        TileMesh {
            surface: self.surface_textures(&mesh.surface, water, cover),
            center: mesh.center,
            axes: [east * reach.x, north * reach.y, up * reach.z].map(|axis| axis.as_vec3()),
            ground,
            skirt_m: mesh.skirt_m,
            has_relief,
            has_ocean: mesh.detail.elevations.lowest_m < TIDAL_TOP_M,
        }
    }

    fn cover_texture(&self, image: &GroundCoverImage) -> wgpu::TextureView {
        let side = image.size as u32;
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("tile ground cover"),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
                mip_level_count: image.mip_count,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &image.mips,
        );
        texture.create_view(&Default::default())
    }

    fn surface_textures(
        &self,
        texels: &[SurfaceTexel],
        water: &WaterImage,
        cover: Option<&GroundCoverImage>,
    ) -> wgpu::BindGroup {
        let side = TILE_SAMPLES as u32;
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("tile surface"),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(texels),
        );
        let view = texture.create_view(&Default::default());
        let water_view = self.water_texture(water);
        let cover_view = cover.map_or_else(
            || self.bare_cover.clone(),
            |image| self.cover_texture(image),
        );
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tile"),
            layout: &self.tile_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.tile_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&water_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&cover_view),
                },
            ],
        })
    }
}

impl TileGrids {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            grids: GridStride::choices(TileId::containing(0, 0.0, 0.0))
                .into_iter()
                .map(|stride| (stride, grid(device, stride)))
                .collect(),
        }
    }

    pub fn batch<'a>(
        &'a mut self,
        gpu: &Gpu,
        eye: DVec3,
        tiles: &'a [(&'a TileMesh, DrawTile)],
    ) -> TileBatch<'a> {
        let instances: Vec<TileInstance> = tiles
            .iter()
            .map(|(tile, drawn)| TileInstance {
                offset: (tile.center - eye).as_vec3(),
                skirt: tile.skirt_m.max(2.0 * drawn.tolerance_m) as f32,
                center: tile.center.as_vec3(),
                has_relief: f32::from(u8::from(tile.has_relief)),
                east: tile.axes[0],
                north: tile.axes[1],
                up: tile.axes[2],
            })
            .collect();
        let strides = tiles
            .iter()
            .flat_map(|(_, drawn)| [drawn.stride, drawn.sea_stride]);
        for stride in strides {
            self.grids
                .entry(stride)
                .or_insert_with(|| grid(&gpu.device, stride));
        }
        TileBatch {
            grids: &self.grids,
            tiles,
            instances: (!instances.is_empty()).then(|| gpu.vertex_buffer(&instances)),
        }
    }
}

impl<'a> TileBatch<'a> {
    pub fn tiles(&self) -> &'a [(&'a TileMesh, DrawTile)] {
        self.tiles
    }

    pub fn draw_ground(&self, pass: &mut wgpu::RenderPass) {
        self.draw(pass, |_, drawn| {
            Some((drawn.stride, self.grids[&drawn.stride].1))
        });
    }

    pub fn draw_ocean(&self, pass: &mut wgpu::RenderPass) {
        self.draw(pass, |tile, drawn| {
            let count = TerrainMesh::surface_index_count(drawn.sea_stride) as u32;
            tile.has_ocean.then_some((drawn.sea_stride, count))
        });
    }

    fn draw(
        &self,
        pass: &mut wgpu::RenderPass,
        choose: impl Fn(&TileMesh, &DrawTile) -> Option<(GridStride, u32)>,
    ) {
        let Some(instances) = &self.instances else {
            return;
        };
        pass.set_vertex_buffer(1, instances.slice(..));
        for (index, (tile, drawn)) in (0_u32..).zip(self.tiles) {
            let Some((stride, count)) = choose(tile, drawn) else {
                continue;
            };
            pass.set_index_buffer(self.grids[&stride].0.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(1, &tile.surface, &[]);
            pass.set_vertex_buffer(0, tile.ground.vertices.slice(..));
            pass.draw_indexed(0..count, 0, index..index + 1);
        }
    }
}

const GROUND_ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Snorm16x4];
const TILE_ATTRIBUTES: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    3 => Float32x3, 4 => Float32, 5 => Float32x3, 6 => Float32,
    7 => Float32x3, 8 => Float32x3, 9 => Float32x3
];

pub fn tile_buffers() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
    [
        Some(vertex_layout::<GroundVertex>(&GROUND_ATTRIBUTES)),
        Some(instance_layout::<TileInstance>(&TILE_ATTRIBUTES)),
    ]
}

pub fn tile_pipeline(
    factory: &PipelineFactory,
    source: &str,
    surface: SurfaceKind,
) -> wgpu::RenderPipeline {
    factory.build(PipelineSpec {
        source,
        uses_tiles: true,
        buffers: &tile_buffers(),
        topology: wgpu::PrimitiveTopology::TriangleList,
        cull_mode: Some(wgpu::Face::Back),
        surface,
    })
}

fn grid(device: &wgpu::Device, stride: GridStride) -> (wgpu::Buffer, u32) {
    let indices = TerrainMesh::indices(stride);
    debug_assert!(indices.iter().all(|index| (*index as usize) < VERTEX_COUNT));
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("grid"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    (buffer, indices.len() as u32)
}
