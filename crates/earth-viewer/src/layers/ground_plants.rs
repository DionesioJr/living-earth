mod area;
mod carpet;
mod carpet_draw;
mod choice;
mod draw;
mod meadow;
mod scatter;
mod species;
pub use species::FARTHEST_PLANT_M;

use bytemuck::{Pod, Zeroable};
use earth_core::vegetation::{PLANT_VERTEX_BYTES, PlantLibrary, PlantModels};
use glam::Vec3;

pub use self::draw::PlantView;
pub use self::meadow::{Meadow, MeadowFolders};
use super::vegetation::textures::upload;
use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout};
use crate::renderer::Gpu;

const LIGHT: &str = include_str!("../shaders/vegetation_light.wgsl");
const SHADER: &str = include_str!("../shaders/ground_plants.wgsl");
const MANIFEST: &str = include_str!("../../../../assets/vegetation/plants.json");
const MODELS: &[u8] = include_bytes!("../../../../assets/vegetation/plants.bin");
const COLOR: &[u8] = include_bytes!("../../../../assets/vegetation/plants_color.png");
const ANISOTROPY: u16 = 4;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Settings {
    mip_bias: f32,
    distance_scale: f32,
    density: f32,
    unused: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Anchor {
    offset: Vec3,
    east: Vec3,
    north: Vec3,
    up: Vec3,
}

pub struct GroundPlantsLayer {
    pipeline: wgpu::RenderPipeline,
    casters: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    materials: wgpu::BindGroup,
    settings: wgpu::Buffer,
    kinds: Vec<PlantModels>,
    shown: std::cell::RefCell<draw::Shown>,
    carpet: carpet_draw::CarpetPipelines,
    carpet_cache: std::cell::RefCell<carpet_draw::CarpetCache>,
}

fn material_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let array = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2Array,
        multisampled: false,
    };
    let uniform = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ground plants"),
        entries: &[
            entry(0, array),
            entry(1, sampler),
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ..entry(2, uniform)
            },
        ],
    })
}

impl GroundPlantsLayer {
    pub fn new(factory: &PipelineFactory, gpu: &Gpu) -> Self {
        use wgpu::util::DeviceExt;
        let device = &gpu.device;
        let model = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Snorm8x4, 2 => Unorm16x2, 3 => Unorm8x4
        ];
        let plant = wgpu::vertex_attr_array![4 => Float32x4, 5 => Unorm8x4, 6 => Unorm8x4];
        let anchor = wgpu::vertex_attr_array![7 => Float32x3, 8 => Float32x3, 9 => Float32x3, 10 => Float32x3];
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: PLANT_VERTEX_BYTES as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &model,
            }),
            Some(instance_layout::<scatter::PlantInstance>(&plant)),
            Some(wgpu::VertexBufferLayout {
                array_stride: 0,
                ..instance_layout::<Anchor>(&anchor)
            }),
        ];
        let layout = material_layout(device);
        let source = [LIGHT, SHADER].join("\n");
        let build = |factory: &PipelineFactory| {
            factory.build_with(
                PipelineSpec {
                    source: &source,
                    uses_tiles: false,
                    buffers: &buffers,
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    surface: SurfaceKind::Cutout,
                },
                &layout,
            )
        };
        let library = PlantLibrary::parse(MANIFEST, MODELS).expect("embedded plant models");
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ground plants"),
                contents,
                usage,
            })
        };
        let vertices = buffer(&library.vertices, wgpu::BufferUsages::VERTEX);
        let indices = buffer(&library.indices, wgpu::BufferUsages::INDEX);
        let settings = buffer(
            bytemuck::bytes_of(&Settings::zeroed()),
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let color = upload(gpu, COLOR, wgpu::TextureFormat::Rgba8UnormSrgb, true);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ground plants"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: ANISOTROPY,
            ..Default::default()
        });
        let materials = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ground plants"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&color),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: settings.as_entire_binding(),
                },
            ],
        });
        Self {
            pipeline: build(factory),
            casters: build(&factory.casting()),
            vertices,
            indices,
            materials,
            settings,
            kinds: library.kinds,
            shown: Default::default(),
            carpet: carpet_draw::CarpetPipelines::new(factory, &layout),
            carpet_cache: Default::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_models_match_the_plants_and_thin_out_with_distance() {
        let library = PlantLibrary::parse(MANIFEST, MODELS).unwrap();
        assert_eq!(library.kinds.len(), species::PLANTS.len());
        for (kind, plant) in library.kinds.iter().zip(species::PLANTS) {
            let name: String = format!("{plant:?}").to_lowercase();
            assert_eq!(kind.name.replace('_', ""), name);
            for variant in &kind.variants {
                assert_eq!(variant.lods.len(), 3);
                assert!(variant.lods[2][1] < variant.lods[0][1], "{name}");
            }
        }
    }
}
