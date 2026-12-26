use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use bytemuck::{Pod, Zeroable};
use earth_core::ground_color::{CLASS_TILE_PIXELS, COLOR_TILE_MIPS, COLOR_TILE_PIXELS};
use glam::Vec4;

use crate::ground_rings::{GroundFrame, RINGS, RingTile, RingWindow, SLOTS_PER_SIDE};
use crate::renderer::Gpu;

const FIRST_BINDING: u32 = 10;
const DETAIL_PIXELS: u32 = 512;
const DETAIL_LAYERS: u32 = 5;
const DETAIL_MIPS: u32 = 10;
const NEUTRAL_DETAIL: u8 = 128;
const ANISOTROPY: u16 = 8;
const COLOR_SIDE: u32 = COLOR_TILE_PIXELS as u32 * SLOTS_PER_SIDE;
const CLASS_SIDE: u32 = CLASS_TILE_PIXELS as u32 * SLOTS_PER_SIDE;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    rings: [Vec4; RINGS],
    east: Vec4,
    north: Vec4,
    loaded: [u32; 4],
}

#[derive(Clone)]
pub struct GroundSurface {
    uniform: wgpu::Buffer,
    color: wgpu::Texture,
    classes: wgpu::Texture,
    detail: wgpu::Texture,
    views: [wgpu::TextureView; 3],
    sampler: wgpu::Sampler,
}

impl GroundSurface {
    pub fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground rings"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let texture = |label, side, layers, mips, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: layers,
                },
                mip_level_count: mips,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let color = texture(
            "ground color rings",
            COLOR_SIDE,
            RINGS as u32,
            COLOR_TILE_MIPS,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        );
        let classes = texture(
            "ground classes",
            CLASS_SIDE,
            1,
            1,
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let detail = texture(
            "ground detail",
            DETAIL_PIXELS,
            DETAIL_LAYERS,
            DETAIL_MIPS,
            wgpu::TextureFormat::R8Unorm,
        );
        let array = wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        };
        let views = [
            color.create_view(&array),
            classes.create_view(&Default::default()),
            detail.create_view(&array),
        ];
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ground"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: ANISOTROPY,
            ..Default::default()
        });
        let surface = Self {
            uniform,
            color,
            classes,
            detail,
            views,
            sampler,
        };
        let neutral =
            vec![NEUTRAL_DETAIL; (DETAIL_PIXELS * DETAIL_PIXELS * DETAIL_LAYERS) as usize];
        surface.write_detail(gpu, neutral);
        surface
    }

    pub fn layout_entries() -> [wgpu::BindGroupLayoutEntry; 5] {
        let entry = |offset, ty| wgpu::BindGroupLayoutEntry {
            binding: FIRST_BINDING + offset,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let texture = |view_dimension| wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension,
            multisampled: false,
        };
        [
            entry(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            entry(1, texture(wgpu::TextureViewDimension::D2Array)),
            entry(2, texture(wgpu::TextureViewDimension::D2)),
            entry(3, texture(wgpu::TextureViewDimension::D2Array)),
            entry(
                4,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ]
    }

    pub fn bind_entries(&self) -> [wgpu::BindGroupEntry<'_>; 5] {
        let entry = |offset, resource| wgpu::BindGroupEntry {
            binding: FIRST_BINDING + offset,
            resource,
        };
        let [color, classes, detail] = &self.views;
        [
            entry(0, self.uniform.as_entire_binding()),
            entry(1, wgpu::BindingResource::TextureView(color)),
            entry(2, wgpu::BindingResource::TextureView(classes)),
            entry(3, wgpu::BindingResource::TextureView(detail)),
            entry(4, wgpu::BindingResource::Sampler(&self.sampler)),
        ]
    }

    fn load_detail(&self, gpu: &Gpu, path: &Path) -> Result<(), String> {
        let failure = |detail: String| format!("Não foi possível ler {}: {detail}", path.display());
        let file = File::open(path).map_err(|error| failure(error.to_string()))?;
        let mut reader = png::Decoder::new(BufReader::new(file))
            .read_info()
            .map_err(|error| failure(error.to_string()))?;
        let expected = (DETAIL_PIXELS * DETAIL_PIXELS * DETAIL_LAYERS) as usize;
        let mut pixels = vec![0; reader.output_buffer_size().unwrap_or(0)];
        reader
            .next_frame(&mut pixels)
            .map_err(|error| failure(error.to_string()))?;
        if pixels.len() != expected {
            return Err(failure("tamanho inesperado".to_owned()));
        }
        self.write_detail(gpu, pixels);
        Ok(())
    }

    fn write_detail(&self, gpu: &Gpu, pixels: Vec<u8>) {
        let layer_bytes = (DETAIL_PIXELS * DETAIL_PIXELS) as usize;
        for (layer, content) in (0..).zip(pixels.chunks_exact(layer_bytes)) {
            let mut level = content.to_vec();
            let mut side = DETAIL_PIXELS;
            for mip in 0..DETAIL_MIPS {
                write(gpu, &self.detail, mip, (0, 0, layer), side, &level, 1);
                let half = (side / 2).max(1) as usize;
                let wide = side as usize;
                level = (0..half * half)
                    .map(|index| {
                        let corner = index / half * 2 * wide + index % half * 2;
                        let total: u32 = [0, 1, wide, wide + 1]
                            .iter()
                            .map(|step| {
                                u32::from(*level.get(corner + step).unwrap_or(&NEUTRAL_DETAIL))
                            })
                            .sum();
                        ((total + 2) / 4) as u8
                    })
                    .collect();
                side /= 2;
            }
        }
    }

    pub fn update(&self, gpu: &Gpu, frame: &GroundFrame) -> Result<(), String> {
        if let Some(path) = &frame.detail {
            self.load_detail(gpu, path)?;
        }
        let RingWindow {
            rings,
            east,
            north,
            loaded,
        } = frame.window;
        let uniform = Uniform {
            rings,
            east,
            north,
            loaded,
        };
        gpu.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        for tile in &frame.tiles {
            self.write_tile(gpu, tile);
        }
        Ok(())
    }

    fn write_tile(&self, gpu: &Gpu, tile: &RingTile) {
        let (across, down) = tile.slot;
        for (mip, pixels) in (0..).zip(&tile.content.mips) {
            let side = COLOR_TILE_PIXELS as u32 >> mip;
            let origin = (across * side, down * side, tile.ring as u32);
            write(gpu, &self.color, mip, origin, side, pixels, 4);
        }
        if tile.ring == 0 {
            let side = CLASS_TILE_PIXELS as u32;
            let empty = vec![0; (side * side * 4) as usize];
            let weights = tile.content.class_weights.as_deref().unwrap_or(&empty);
            write(
                gpu,
                &self.classes,
                0,
                (across * side, down * side, 0),
                side,
                weights,
                4,
            );
        }
    }
}

fn write(
    gpu: &Gpu,
    texture: &wgpu::Texture,
    mip: u32,
    origin: (u32, u32, u32),
    side: u32,
    pixels: &[u8],
    bytes_per_pixel: u32,
) {
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: mip,
            origin: wgpu::Origin3d {
                x: origin.0,
                y: origin.1,
                z: origin.2,
            },
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(side * bytes_per_pixel),
            rows_per_image: Some(side),
        },
        wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
    );
}
