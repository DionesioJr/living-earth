mod cascade;
mod pipeline;

use bytemuck::{Pod, Zeroable};
use earth_core::lod::DrawTile;
use glam::{DVec3, Mat4, Vec4};

pub use self::cascade::Cascade;
pub use self::cascade::casting_range_m;
use self::cascade::{CASCADES, Light, MAP_SIZE};
pub use self::pipeline::{RECEIVE, caster_pipeline};
use super::PipelineFactory;
use super::buildings::{BuildingBlock, BuildingLayer};
use super::city_details::{CityDetailsBlock, CityDetailsLayer};
use super::facades::FacadeView;
use super::near_facades::NearView;
use super::railways::{RailwayBlock, RailwayLayer};
use super::remarkable::{RemarkableBlock, RemarkableLayer};
use super::snow::SnowTexture;
use super::terrain::TerrainLayer;
use super::tiles::{TileGrids, TileMesh};
use super::vegetation::{TreeCluster, VegetationLayer};
use crate::camera::Pose;
use crate::renderer::{Environment, Gpu};
use crate::stats;
use crate::tile_stream::casters::Casters;
use crate::visibility::{Sight, TURN_MARGIN_DEG};

const SOFT_FROM_REACH: f64 = 0.75;
const CASCADES_WHEN_SLOW: usize = 2;
const FRAMES_BETWEEN_LOADS: u64 = 3;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    matrices: [Mat4; CASCADES],
    light: Vec4,
    texels_and_count: Vec4,
    softness: Vec4,
}

pub struct ShadowScene<'a> {
    pub terrain: Vec<(&'a TileMesh, DrawTile)>,
    pub buildings: Casters<'a, BuildingBlock>,
    pub near_facades: Option<NearView<'a>>,
    pub city_details: Casters<'a, CityDetailsBlock>,
    pub railways: Casters<'a, RailwayBlock>,
    pub remarkable: Casters<'a, RemarkableBlock>,
    pub vegetation: Casters<'a, TreeCluster>,
    pub height_above_ground_m: f64,
    pub exaggeration: f64,
    pub reach: f64,
}

#[derive(Clone)]
pub struct ShadowMaps {
    uniform: wgpu::Buffer,
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

struct MapPass {
    globals: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    target: wgpu::TextureView,
    cached: Option<Drawn>,
}

#[derive(Clone, Copy)]
struct Drawn {
    cascade: Cascade,
    casters: u64,
    frame: u64,
    forward: DVec3,
}

pub struct ShadowLayer {
    passes: Vec<MapPass>,
    terrain: TerrainLayer,
    buildings: BuildingLayer,
    city_details: CityDetailsLayer,
    railways: RailwayLayer,
    remarkable: RemarkableLayer,
    exaggeration: f64,
    frame: u64,
}

pub fn layout_entries() -> [wgpu::BindGroupLayoutEntry; 3] {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    [
        entry(
            3,
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        ),
        entry(
            4,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
        ),
        entry(
            5,
            wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
        ),
    ]
}

fn depth_texture(device: &wgpu::Device, size: u32, layers: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadow maps"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        texture_binding_view_dimension: None,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn array_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

impl ShadowMaps {
    pub fn new(device: &wgpu::Device, texture: &wgpu::Texture) -> Self {
        Self {
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shadows"),
                size: size_of::<Uniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            view: array_view(texture),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("shadows"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                compare: Some(wgpu::CompareFunction::GreaterEqual),
                ..Default::default()
            }),
        }
    }

    pub fn texture(device: &wgpu::Device) -> wgpu::Texture {
        depth_texture(device, MAP_SIZE, CASCADES as u32)
    }

    pub fn entries(&self) -> [wgpu::BindGroupEntry<'_>; 3] {
        [
            wgpu::BindGroupEntry {
                binding: 3,
                resource: self.uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&self.view),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
        ]
    }
}

impl ShadowLayer {
    pub fn new(
        factory: &PipelineFactory,
        gpu: &Gpu,
        layout: &wgpu::BindGroupLayout,
        snow: &SnowTexture,
        shared: &[wgpu::BindGroupEntry],
        texture: &wgpu::Texture,
        maps: &ShadowMaps,
    ) -> Self {
        let device = &gpu.device;
        let unused = ShadowMaps {
            uniform: maps.uniform.clone(),
            view: array_view(&depth_texture(device, 1, 1)),
            sampler: maps.sampler.clone(),
        };
        let passes = (0..CASCADES as u32)
            .map(|layer| {
                let globals = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("shadow globals"),
                    size: factory.globals_size,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let mut entries = vec![
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: globals.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&snow.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&snow.sampler),
                    },
                ];
                entries.extend(unused.entries());
                entries.extend_from_slice(shared);
                MapPass {
                    bind_group: device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("shadow globals"),
                        layout,
                        entries: &entries,
                    }),
                    globals,
                    target: texture.create_view(&wgpu::TextureViewDescriptor {
                        dimension: Some(wgpu::TextureViewDimension::D2),
                        base_array_layer: layer,
                        array_layer_count: Some(1),
                        ..Default::default()
                    }),
                    cached: None,
                }
            })
            .collect();
        let casting = factory.casting();
        Self {
            passes,
            terrain: TerrainLayer::new(&casting),
            buildings: BuildingLayer::new(&casting, gpu),
            city_details: CityDetailsLayer::new(&casting),
            railways: RailwayLayer::new(&casting),
            remarkable: RemarkableLayer::new(&casting),
            exaggeration: 1.0,
            frame: 0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        maps: &ShadowMaps,
        grids: &mut TileGrids,
        vegetation: Option<&VegetationLayer>,
        globals: &[u8],
        environment: &Environment,
        eye: DVec3,
        up: DVec3,
        scene: Option<&ShadowScene>,
        (pose, aspect): (&Pose, f64),
    ) {
        let mut uniform = Uniform::zeroed();
        let lit = scene
            .filter(|_| environment.uses_real_sun)
            .and_then(|scene| {
                let moon = environment.moon.truncate().as_dvec3();
                let moon_light = f64::from(environment.moon.w);
                let light = cascade::light(environment.sun_direction, moon, moon_light, up)?;
                let scale = cascade::scale(scene.height_above_ground_m)?;
                Some((scene, light, scale))
            });
        let Some((scene, light, scale)) = lit else {
            gpu.queue
                .write_buffer(&maps.uniform, 0, bytemuck::bytes_of(&uniform));
            return;
        };
        self.frame += 1;
        let soft = scene.reach >= SOFT_FROM_REACH;
        let count = if soft { CASCADES } else { CASCADES_WHEN_SLOW };
        let focus = eye - up * scene.height_above_ground_m;
        let casters = signature(scene).wrapping_add(u64::from(vegetation.is_some()));
        for cascade in self.stale(scene, light, scale, focus, count, (casters, pose.forward)) {
            let half = cascade::half_m(cascade, scale);
            let placed = Cascade::around(focus, half, light.direction);
            let view = Sight::view(pose, aspect, scene.exaggeration);
            let sight = view.shadow(pose, aspect, placed, light.direction);
            self.draw_map(
                gpu, encoder, grids, vegetation, globals, &sight, scene, &placed, cascade,
            );
            self.passes[cascade].cached = Some(Drawn {
                cascade: placed,
                casters,
                frame: self.frame,
                forward: pose.forward,
            });
        }
        let mut texels = Vec4::ZERO;
        for (index, pass) in self.passes.iter().take(count).enumerate() {
            if let Some(Drawn { cascade, .. }) = &pass.cached {
                uniform.matrices[index] = cascade.matrix(eye);
                texels[index] = cascade.texel_m() as f32;
            }
        }
        texels.w = count as f32;
        uniform.texels_and_count = texels;
        uniform.light = light.direction.as_vec3().extend(light.strength as f32);
        uniform.softness.x = f32::from(u8::from(soft));
        gpu.queue
            .write_buffer(&maps.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    fn stale(
        &mut self,
        scene: &ShadowScene,
        light: Light,
        scale: f64,
        focus: DVec3,
        count: usize,
        (casters, forward): (u64, DVec3),
    ) -> Vec<usize> {
        if scene.exaggeration != self.exaggeration {
            self.exaggeration = scene.exaggeration;
            self.passes.iter_mut().for_each(|pass| pass.cached = None);
        }
        let scores: Vec<f64> = (0..count)
            .map(|index| {
                self.passes[index].cached.map_or(f64::INFINITY, |drawn| {
                    let half = cascade::half_m(index, scale);
                    let turned = drawn.forward.angle_between(forward).to_degrees();
                    let turn = if turned > TURN_MARGIN_DEG {
                        f64::INFINITY
                    } else {
                        turned / (TURN_MARGIN_DEG / 2.0)
                    };
                    let moved = drawn
                        .cascade
                        .staleness(focus, half, light.direction, index)
                        .max(turn);
                    let age = self.frame - drawn.frame;
                    if drawn.casters != casters && age >= FRAMES_BETWEEN_LOADS {
                        moved.max(1.0 + age as f64 * 1.0e-6)
                    } else {
                        moved
                    }
                })
            })
            .collect();
        let most_stale = (0..count)
            .filter(|index| scores[*index] >= 1.0 && scores[*index].is_finite())
            .max_by(|a, b| scores[*a].total_cmp(&scores[*b]));
        (0..count)
            .filter(|index| scores[*index].is_infinite() || most_stale == Some(*index))
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_map(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        grids: &mut TileGrids,
        vegetation: Option<&VegetationLayer>,
        globals: &[u8],
        sight: &Sight,
        scene: &ShadowScene,
        cascade: &Cascade,
        index: usize,
    ) {
        let eye = sight.eye;
        let map = &self.passes[index];
        stats::begin_shadow(index);
        let mut bytes = globals.to_vec();
        let matrix = cascade.matrix(eye);
        bytes[..size_of::<Mat4>()].copy_from_slice(bytemuck::bytes_of(&matrix));
        gpu.queue.write_buffer(&map.globals, 0, &bytes);
        let terrain: Vec<(&TileMesh, DrawTile)> = scene
            .terrain
            .iter()
            .filter(|(mesh, _)| {
                let (center, radius) = mesh.bounding_sphere();
                cascade.reaches(center, radius)
            })
            .copied()
            .collect();
        let buildings: Vec<&BuildingBlock> = scene
            .buildings
            .blocks
            .iter()
            .filter(|(center, _)| cascade.reaches(*center, crate::tile_stream::TILE_RADIUS_M))
            .map(|(_, block)| *block)
            .collect();
        let trees: Vec<&TreeCluster> = scene
            .vegetation
            .blocks
            .iter()
            .filter(|(center, _)| cascade.reaches(*center, crate::tile_stream::TILE_RADIUS_M))
            .map(|(_, cluster)| *cluster)
            .collect();
        let details: Vec<&CityDetailsBlock> = scene
            .city_details
            .blocks
            .iter()
            .filter(|(center, _)| cascade.reaches(*center, crate::tile_stream::TILE_RADIUS_M))
            .map(|(_, block)| *block)
            .collect();
        let railways: Vec<&RailwayBlock> = scene
            .railways
            .blocks
            .iter()
            .filter(|(center, _)| cascade.reaches(*center, crate::tile_stream::TILE_RADIUS_M))
            .map(|(_, block)| *block)
            .collect();
        let remarkable: Vec<&RemarkableBlock> = scene
            .remarkable
            .blocks
            .iter()
            .filter(|(center, _)| cascade.reaches(*center, crate::tile_stream::TILE_RADIUS_M))
            .map(|(_, block)| *block)
            .collect();
        let tiles = grids.batch(gpu, eye, &terrain);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &map.target,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &map.bind_group, &[]);
        self.terrain.draw(&mut pass, &tiles);
        let facades = FacadeView {
            near: scene.near_facades,
            ..FacadeView::default()
        };
        self.buildings
            .draw(gpu, &mut pass, sight, &buildings, facades, None);
        self.city_details
            .draw_casters(gpu, &mut pass, sight, &details);
        self.railways.draw(gpu, &mut pass, sight, &railways);
        self.remarkable.draw(gpu, &mut pass, sight, &remarkable);
        if let Some(vegetation) = vegetation {
            vegetation.draw_casters(gpu, &mut pass, eye, &trees, index, |position, radius| {
                sight.shows_sphere(eye + position, radius)
            });
        }
    }
}

fn signature(scene: &ShadowScene) -> u64 {
    let terrain = scene.terrain.iter().fold(0_u64, |sum, (_, drawn)| {
        let mut hasher = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&drawn.id, &mut hasher);
        sum.wrapping_add(std::hash::Hasher::finish(&hasher))
    });
    terrain
        .wrapping_add(scene.buildings.signature.rotate_left(1))
        .wrapping_add(scene.vegetation.signature.rotate_left(2))
        .wrapping_add(scene.city_details.signature.rotate_left(3))
        .wrapping_add(scene.remarkable.signature.rotate_left(4))
        .wrapping_add(scene.railways.signature.rotate_left(5))
        .wrapping_add(
            scene
                .near_facades
                .map_or(0, |near| near.mesh.generation)
                .rotate_left(6),
        )
}
