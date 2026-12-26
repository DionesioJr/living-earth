use earth_core::vegetation::Species;

use crate::renderer::Gpu;

pub const CREDIT: &str = "Plantas, folhas e cascas: Poly Haven e ambientCG (CC0); espécies e plantas pequenas ilustrativas";

const LEAF_COLOR: &[u8] = include_bytes!("../../../../../assets/vegetation/leaves_color.png");
const LEAF_NORMAL: &[u8] = include_bytes!("../../../../../assets/vegetation/leaves_normal.png");
const BARK_COLOR: &[u8] = include_bytes!("../../../../../assets/vegetation/bark_color.png");
const BARK_NORMAL: &[u8] = include_bytes!("../../../../../assets/vegetation/bark_normal.png");
const SIZE: u32 = 1024;
const LEVELS: u32 = 9;
const CUTOFF: f32 = 0.5;

pub struct Textures {
    pub leaf_color: wgpu::TextureView,
    pub leaf_normal: wgpu::TextureView,
    pub bark_color: wgpu::TextureView,
    pub bark_normal: wgpu::TextureView,
}

struct Image {
    layers: u32,
    pixels: Vec<u8>,
}

fn decode(bytes: &[u8]) -> Image {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("embedded vegetation texture");
    let size = reader
        .output_buffer_size()
        .expect("vegetation texture size");
    let mut pixels = vec![0; size];
    let info = reader
        .next_frame(&mut pixels)
        .expect("embedded vegetation texture");
    if info.color_type == png::ColorType::Rgb {
        pixels = pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[red, green, blue]| [red, green, blue, 255])
            .collect();
    }
    Image {
        layers: info.height / SIZE,
        pixels,
    }
}

fn halve(pixels: &[u8], width: usize) -> Vec<u8> {
    let half = width / 2;
    let mut out = Vec::with_capacity(half * half * 4);
    for y in 0..half {
        for x in 0..half {
            let start = (y * 2 * width + x * 2) * 4;
            let four = [start, start + 4, start + width * 4, start + width * 4 + 4];
            for channel in 0..4 {
                let sum: u32 = four.iter().map(|at| u32::from(pixels[at + channel])).sum();
                out.push(((sum + 2) / 4) as u8);
            }
        }
    }
    out
}

fn coverage(pixels: &[u8], gain: f32) -> f32 {
    let limit = CUTOFF * 255.0 / gain;
    let inside = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| f32::from(pixel[3]) > limit);
    inside.count() as f32 / (pixels.len() / 4) as f32
}

fn keep_coverage(pixels: &mut [u8], wanted: f32) {
    let (mut low, mut high) = (0.5, 4.0);
    for _ in 0..10 {
        let middle = (low + high) / 2.0;
        if coverage(pixels, middle) < wanted {
            low = middle;
        } else {
            high = middle;
        }
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel[3] = (f32::from(pixel[3]) * high).min(255.0) as u8;
    }
}

fn mip_chain(layer: &[u8], keeps_coverage: bool) -> Vec<u8> {
    let wanted = coverage(layer, 1.0);
    let mut plain = layer.to_vec();
    let mut chain = layer.to_vec();
    for level in 1..LEVELS {
        plain = halve(&plain, (SIZE >> (level - 1)) as usize);
        let mut shown = plain.clone();
        if keeps_coverage {
            keep_coverage(&mut shown, wanted);
        }
        chain.extend(shown);
    }
    chain
}

pub(in crate::layers) fn upload(
    gpu: &Gpu,
    bytes: &[u8],
    format: wgpu::TextureFormat,
    cuts: bool,
) -> wgpu::TextureView {
    use wgpu::util::DeviceExt;
    let image = decode(bytes);
    let layer_bytes = (SIZE * SIZE * 4) as usize;
    let data: Vec<u8> = image
        .pixels
        .chunks_exact(layer_bytes)
        .flat_map(|layer| mip_chain(layer, cuts))
        .collect();
    gpu.device
        .create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("vegetation"),
                size: wgpu::Extent3d {
                    width: SIZE,
                    height: SIZE,
                    depth_or_array_layers: image.layers,
                },
                mip_level_count: LEVELS,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &data,
        )
        .create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
}

impl Textures {
    pub fn load(gpu: &Gpu) -> Self {
        let srgb = wgpu::TextureFormat::Rgba8UnormSrgb;
        let linear = wgpu::TextureFormat::Rgba8Unorm;
        debug_assert_eq!(decode(LEAF_COLOR).layers as usize, Species::ALL.len());
        Self {
            leaf_color: upload(gpu, LEAF_COLOR, srgb, true),
            leaf_normal: upload(gpu, LEAF_NORMAL, linear, false),
            bark_color: upload(gpu, BARK_COLOR, srgb, false),
            bark_normal: upload(gpu, BARK_NORMAL, linear, false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_species_has_leaves_and_gaps_at_every_mip() {
        let image = decode(LEAF_COLOR);
        assert_eq!(image.layers as usize, Species::ALL.len());
        for layer in image.pixels.as_chunks::<{ (SIZE * SIZE * 4) as usize }>().0 {
            let wanted = coverage(layer, 1.0);
            assert!((0.3..0.8).contains(&wanted), "{wanted}");
            let chain = mip_chain(layer, true);
            let mut start = 0;
            for level in 0..5 {
                let length = ((SIZE >> level).pow(2) * 4) as usize;
                let kept = coverage(&chain[start..start + length], 1.0);
                assert!((kept - wanted).abs() < 0.05, "{level}: {kept} {wanted}");
                start += length;
            }
        }
    }

    #[test]
    fn normals_and_bark_match_the_layers() {
        assert_eq!(decode(LEAF_NORMAL).layers as usize, Species::ALL.len());
        assert_eq!(decode(BARK_COLOR).layers, decode(BARK_NORMAL).layers);
    }
}
