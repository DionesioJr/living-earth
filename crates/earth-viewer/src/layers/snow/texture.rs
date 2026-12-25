use wgpu::util::DeviceExt;

use super::SnowFrame;
use super::cube::{FACE_SIDE, Texel};
use crate::renderer::Gpu;

pub struct SnowTexture {
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    is_empty: bool,
}

impl SnowTexture {
    pub fn empty(gpu: &Gpu) -> Self {
        Self::new(gpu, 1, &[[0; 2]; 6], true)
    }

    pub fn load(&mut self, gpu: &Gpu, frame: &SnowFrame) -> bool {
        let was_empty = self.is_empty;
        if was_empty {
            *self = Self::new(gpu, FACE_SIDE as u32, &frame.field.faces, false);
        }
        was_empty
    }

    fn new(gpu: &Gpu, side: u32, faces: &[Texel], is_empty: bool) -> Self {
        let texture = gpu.device.create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("snow"),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 6,
                },
                mip_level_count: side.ilog2() + 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: wgpu::TextureFormat::Rg8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(faces),
        );
        Self {
            view: texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::Cube),
                ..Default::default()
            }),
            sampler: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("snow"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            is_empty,
        }
    }
}
