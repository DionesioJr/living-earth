use bytemuck::{Pod, Zeroable};

use crate::renderer::Gpu;

const COLORS: &[u8] = include_bytes!("../../../../../assets/streets/color.png");
const NORMALS: &[u8] = include_bytes!("../../../../../assets/streets/normal.png");
const MAP_SIZE: u32 = 512;
const MIP_LEVELS: u32 = MAP_SIZE.ilog2() + 1;
const DETAIL_REACH_M: f64 = 600.0;
const SIMPLE_BELOW_REACH: f64 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreetDetailLevel {
    Simple,
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreetDetail {
    pub level: StreetDetailLevel,
    pub distance_m: f64,
}

impl StreetDetail {
    pub fn for_reach(reach: f64) -> Self {
        let level = if reach < SIMPLE_BELOW_REACH {
            StreetDetailLevel::Simple
        } else {
            StreetDetailLevel::Complete
        };
        Self {
            level,
            distance_m: DETAIL_REACH_M * reach,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Settings {
    complete: f32,
    distance_m: f32,
    unused: [f32; 2],
}

pub struct StreetMaterials {
    pub layout: wgpu::BindGroupLayout,
    pub group: wgpu::BindGroup,
    settings: wgpu::Buffer,
}

impl StreetMaterials {
    pub fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let settings = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("street detail"),
            size: size_of::<Settings>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("street materials"),
            entries: &[
                entry(0, texture),
                entry(1, texture),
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
            ],
        });
        let colors = upload(gpu, COLORS, wgpu::TextureFormat::Rgba8UnormSrgb);
        let normals = upload(gpu, NORMALS, wgpu::TextureFormat::Rgba8Unorm);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("street materials"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("street materials"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&colors),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&normals),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: settings.as_entire_binding(),
                },
            ],
        });
        Self {
            layout,
            group,
            settings,
        }
    }

    pub fn set_detail(&self, gpu: &Gpu, detail: StreetDetail) {
        let settings = Settings {
            complete: f32::from(u8::from(detail.level == StreetDetailLevel::Complete)),
            distance_m: detail.distance_m as f32,
            unused: [0.0; 2],
        };
        gpu.queue
            .write_buffer(&self.settings, 0, bytemuck::bytes_of(&settings));
    }
}

fn decode(bytes: &[u8]) -> (u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("embedded street materials");
    let size = reader.output_buffer_size().expect("street material size");
    let mut pixels = vec![0; size];
    let info = reader
        .next_frame(&mut pixels)
        .expect("embedded street materials");
    let pixels = match info.color_type {
        png::ColorType::Rgb => pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[red, green, blue]| [red, green, blue, u8::MAX])
            .collect(),
        _ => pixels,
    };
    (info.height / MAP_SIZE, pixels)
}

fn from_srgb(value: u8) -> f32 {
    let value = f32::from(value) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(value: f32) -> u8 {
    let encoded = if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round() as u8
}

fn halved(pixels: &[u8], size: usize, is_srgb: bool) -> Vec<u8> {
    let half = size / 2;
    let mut smaller = Vec::with_capacity(half * half * 4);
    for index in 0..half * half {
        let start = (index / half * 2 * size + index % half * 2) * 4;
        for channel in 0..4 {
            let texels = [0, 4, size * 4, size * 4 + 4].map(|step| pixels[start + step + channel]);
            smaller.push(if is_srgb && channel < 3 {
                to_srgb(texels.map(from_srgb).iter().sum::<f32>() / 4.0)
            } else {
                ((texels.map(u32::from).iter().sum::<u32>() + 2) / 4) as u8
            });
        }
    }
    smaller
}

fn upload(gpu: &Gpu, bytes: &[u8], format: wgpu::TextureFormat) -> wgpu::TextureView {
    let (layers, pixels) = decode(bytes);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("street materials"),
        size: wgpu::Extent3d {
            width: MAP_SIZE,
            height: MAP_SIZE,
            depth_or_array_layers: layers,
        },
        mip_level_count: MIP_LEVELS,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let layer_bytes = (MAP_SIZE * MAP_SIZE * 4) as usize;
    for (layer, first) in pixels.chunks_exact(layer_bytes).enumerate() {
        let mut level_pixels = first.to_vec();
        for level in 0..MIP_LEVELS {
            let size = MAP_SIZE >> level;
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &level_pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size * 4),
                    rows_per_image: Some(size),
                },
                wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
            );
            if size > 1 {
                level_pixels = halved(
                    &level_pixels,
                    size as usize,
                    format == wgpu::TextureFormat::Rgba8UnormSrgb,
                );
            }
        }
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_maps_hold_the_same_six_floors() {
        let (colors, color_pixels) = decode(COLORS);
        let (normals, normal_pixels) = decode(NORMALS);
        assert_eq!((colors, normals), (6, 6));
        assert_eq!(color_pixels.len(), normal_pixels.len());
    }

    #[test]
    fn the_lowest_quality_draws_flat_floors() {
        assert_eq!(
            StreetDetail::for_reach(0.5).level,
            StreetDetailLevel::Simple
        );
        assert_eq!(
            StreetDetail::for_reach(1.5).level,
            StreetDetailLevel::Complete
        );
        assert_eq!(StreetDetail::for_reach(1.5).distance_m, 900.0);
    }
}
