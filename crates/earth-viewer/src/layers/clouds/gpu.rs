use wgpu::util::DeviceExt;

use super::maps::{COVER_SIZE, StepMaps, WIND_SIZE};
use super::{Noises, Sky};
use crate::renderer::Gpu;

pub struct Textures {
    steps: [wgpu::Texture; 5],
    pub step_views: [wgpu::TextureView; 5],
    pub noise_views: [wgpu::TextureView; 4],
    pub sampler: wgpu::Sampler,
    pub blue_view: wgpu::TextureView,
    pub loaded: [Option<StepMaps>; 2],
}

fn mipped_plane(side: usize, texels: &[[u8; 4]]) -> (Vec<u8>, u32) {
    let mut level = texels.to_vec();
    let mut bytes = bytemuck::cast_slice(&level).to_vec();
    let mut side = side;
    let mut count = 1;
    while side > 1 {
        side /= 2;
        level = (0..side * side)
            .map(|index| {
                let corner = index / side * 4 * side + index % side * 2;
                let four = [corner, corner + 1, corner + 2 * side, corner + 2 * side + 1];
                average(&level, four)
            })
            .collect();
        bytes.extend_from_slice(bytemuck::cast_slice(&level));
        count += 1;
    }
    (bytes, count)
}

fn mipped_volume(side: usize, texels: &[[u8; 4]]) -> (Vec<u8>, u32) {
    let mut level = texels.to_vec();
    let mut bytes = bytemuck::cast_slice(&level).to_vec();
    let mut side = side;
    let mut count = 1;
    while side > 1 {
        let above = side;
        side /= 2;
        level = (0..side * side * side)
            .map(|index| {
                let (x, y, z) = (index % side, index / side % side, index / (side * side));
                let corner = (z * 2 * above + y * 2) * above + x * 2;
                let layer = above * above;
                let front = average(&level, [0, 1, above, above + 1].map(|at| corner + at));
                let back = average(
                    &level,
                    [0, 1, above, above + 1].map(|at| corner + layer + at),
                );
                std::array::from_fn(|c| {
                    (u16::from(front[c]) + u16::from(back[c])).div_ceil(2) as u8
                })
            })
            .collect();
        bytes.extend_from_slice(bytemuck::cast_slice(&level));
        count += 1;
    }
    (bytes, count)
}

fn average(level: &[[u8; 4]], four: [usize; 4]) -> [u8; 4] {
    std::array::from_fn(|channel| {
        let sum: u16 = four.iter().map(|at| u16::from(level[*at][channel])).sum();
        ((sum + 2) / 4) as u8
    })
}

fn noise(gpu: &Gpu, side: usize, texels: &[[u8; 4]], is_volume: bool) -> wgpu::TextureView {
    let (bytes, mip_level_count) = if is_volume {
        mipped_volume(side, texels)
    } else {
        mipped_plane(side, texels)
    };
    noise_texture(gpu, side, mip_level_count, is_volume, &bytes)
}

fn noise_texture(
    gpu: &Gpu,
    side: usize,
    mip_level_count: u32,
    is_volume: bool,
    bytes: &[u8],
) -> wgpu::TextureView {
    let side = side as u32;
    gpu.device
        .create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("cloud noise"),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: if is_volume { side } else { 1 },
                },
                mip_level_count,
                sample_count: 1,
                dimension: if is_volume {
                    wgpu::TextureDimension::D3
                } else {
                    wgpu::TextureDimension::D2
                },
                texture_binding_view_dimension: None,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytes,
        )
        .create_view(&Default::default())
}

fn two_layers(gpu: &Gpu, (width, height): (usize, usize)) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cloud weather"),
        size: wgpu::Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: 2,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        texture_binding_view_dimension: None,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn blue_noise(gpu: &Gpu) -> wgpu::TextureView {
    let (side, texels) = decode_blue_noise();
    noise_texture(gpu, side, 1, false, bytemuck::cast_slice(&texels))
}

pub fn decode_blue_noise() -> (usize, Vec<[u8; 4]>) {
    let bytes = include_bytes!("../../../../../assets/clouds/blue_noise_64.png");
    let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes[..]))
        .read_info()
        .expect("embedded blue noise is a valid PNG");
    let mut pixels = vec![0; reader.output_buffer_size().expect("small image")];
    let info = reader
        .next_frame(&mut pixels)
        .expect("embedded blue noise is a valid PNG");
    let channels = info.color_type.samples();
    let texels = pixels[..info.buffer_size()]
        .chunks(channels)
        .map(|pixel| [pixel[0], pixel[0], pixel[0], 255])
        .collect();
    (info.width as usize, texels)
}

fn side_of(texels: &[[u8; 4]], dimensions: u32) -> usize {
    (texels.len() as f64)
        .powf(1.0 / f64::from(dimensions))
        .round() as usize
}

impl Textures {
    pub fn new(gpu: &Gpu, noises: &Noises) -> Self {
        let steps = [COVER_SIZE, COVER_SIZE, COVER_SIZE, WIND_SIZE, WIND_SIZE]
            .map(|size| two_layers(gpu, size));
        let step_views = std::array::from_fn(|i| {
            steps[i].create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        });
        let plane = |texels: &[[u8; 4]]| noise(gpu, side_of(texels, 2), texels, false);
        let volume = |texels: &[[u8; 4]]| noise(gpu, side_of(texels, 3), texels, true);
        let noise_views = [
            plane(&noises.placement),
            plane(&noises.sheets),
            volume(&noises.billows),
            volume(&noises.erosion),
        ];
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cloud noise"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Self {
            steps,
            step_views,
            noise_views,
            sampler,
            blue_view: blue_noise(gpu),
            loaded: [None, None],
        }
    }

    pub fn load(&mut self, gpu: &Gpu, sky: &Sky, wanted: [usize; 2]) {
        for (layer, step) in wanted.into_iter().enumerate() {
            if self.loaded[layer].as_ref().is_some_and(|m| m.step == step) {
                continue;
            }
            let other = 1 - layer;
            let reused = self.loaded[other].take_if(|m| m.step == step && m.step != wanted[other]);
            let maps = reused.unwrap_or_else(|| StepMaps::build(&sky.forecast, &sky.ground, step));
            self.write(gpu, layer, &maps);
            self.loaded[layer] = Some(maps);
        }
    }

    pub fn write(&self, gpu: &Gpu, layer: usize, maps: &StepMaps) {
        let contents = [
            (&maps.cover, COVER_SIZE),
            (&maps.shape, COVER_SIZE),
            (&maps.form, COVER_SIZE),
            (&maps.wind, WIND_SIZE),
            (&maps.upper_wind, WIND_SIZE),
        ];
        for (texture, (texels, (width, height))) in self.steps.iter().zip(contents) {
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytemuck::cast_slice(texels),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width as u32 * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: width as u32,
                    height: height as u32,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
}
