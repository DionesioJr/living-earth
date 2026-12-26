use bytemuck::{Pod, Zeroable};
use earth_core::buildings::{MOST_STYLES, StyleRecord};

use super::facade_materials;
use super::facade_quality::FacadeQuality;
use super::near_facades::NearView;
use crate::renderer::Gpu;

const MATERIALS: &[u8] = include_bytes!("../../../../assets/facades/materials.png");
const MATERIAL_SIZE: u32 = 512;
const MIP_LEVELS: u32 = MATERIAL_SIZE.ilog2() + 1;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Settings {
    shown: f32,
    detail: f32,
    level: f32,
    relief_m: f32,
}

#[derive(Clone, Copy, Default)]
pub struct FacadeView<'a> {
    pub shown: bool,
    pub reach: f64,
    pub styles: &'a [StyleRecord],
    pub quality: FacadeQuality,
    pub near: Option<NearView<'a>>,
}

pub struct Facades {
    pub layout: wgpu::BindGroupLayout,
    pub group: wgpu::BindGroup,
    settings: wgpu::Buffer,
    styles: wgpu::Buffer,
}

impl Facades {
    pub fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let settings = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("facades"),
            size: size_of::<Settings>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let styles = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("facade styles"),
            size: (MOST_STYLES * size_of::<StyleRecord>()) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("facades"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(
                    3,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(4, material_array()),
                entry(5, material_array()),
            ],
        });
        let materials = upload_materials(gpu);
        let albedo = facade_materials::albedo(gpu);
        let surface = facade_materials::surface(gpu);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("facades"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("facades"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: settings.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&materials),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: styles.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&albedo),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&surface),
                },
            ],
        });
        Self {
            layout,
            group,
            settings,
            styles,
        }
    }

    pub fn prepare(&self, gpu: &Gpu, view: FacadeView) {
        let settings = Settings {
            shown: f32::from(u8::from(view.shown)),
            detail: view.reach as f32,
            level: view.quality.level as u8 as f32,
            relief_m: view.quality.relief_m as f32,
        };
        gpu.queue
            .write_buffer(&self.settings, 0, bytemuck::bytes_of(&settings));
        if !view.styles.is_empty() {
            gpu.queue
                .write_buffer(&self.styles, 0, bytemuck::cast_slice(view.styles));
        }
    }
}

fn material_array() -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2Array,
        multisampled: false,
    }
}

fn decode_materials() -> (u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::Cursor::new(MATERIALS));
    let mut reader = decoder.read_info().expect("embedded facade materials");
    let size = reader.output_buffer_size().expect("facade material size");
    let mut pixels = vec![0; size];
    let info = reader
        .next_frame(&mut pixels)
        .expect("embedded facade materials");
    (info.height / MATERIAL_SIZE, pixels)
}

fn halved(pixels: &[u8], size: usize) -> Vec<u8> {
    let half = size / 2;
    (0..half * half)
        .map(|index| {
            let start = index / half * 2 * size + index % half * 2;
            let sum: u32 = [0, 1, size, size + 1]
                .iter()
                .map(|step| u32::from(pixels[start + step]))
                .sum();
            ((sum + 2) / 4) as u8
        })
        .collect()
}

fn upload_materials(gpu: &Gpu) -> wgpu::TextureView {
    let (layers, pixels) = decode_materials();
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("facade materials"),
        size: wgpu::Extent3d {
            width: MATERIAL_SIZE,
            height: MATERIAL_SIZE,
            depth_or_array_layers: layers,
        },
        mip_level_count: MIP_LEVELS,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        texture_binding_view_dimension: None,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let layer_bytes = (MATERIAL_SIZE * MATERIAL_SIZE) as usize;
    for (layer, first) in (0..layers).zip(pixels.chunks_exact(layer_bytes)) {
        let mut level_pixels = first.to_vec();
        for level in 0..MIP_LEVELS {
            let size = MATERIAL_SIZE >> level;
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &level_pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size),
                    rows_per_image: Some(size),
                },
                wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
            );
            if size > 1 {
                level_pixels = halved(&level_pixels, size as usize);
            }
        }
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}
