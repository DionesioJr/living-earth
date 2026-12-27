use std::io::Cursor;

use bytemuck::{Pod, Zeroable};
use earth_core::geodesy::Geodetic;
use wgpu::util::DeviceExt;

use crate::renderer::Gpu;

const COLOR_MAP: &[u8] = include_bytes!("../../../../../assets/water/recife_water_color.png");
const REEF_MAP: &[u8] = include_bytes!("../../../../../assets/water/recife_reef_distance.png");
const COLOR_BOUNDS: [f64; 4] = [-35.22, -8.28, -34.66, -7.72];
const REEF_BOUNDS: [f64; 4] = [-34.935, -8.200, -34.835, -8.030];
const METRES_PER_LATITUDE_DEGREE: f64 = 110_574.0;
const METRES_PER_LONGITUDE_DEGREE: f64 = 111_320.0;
const NOISE_PERIOD_M: f64 = 40_000.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct Uniform {
    east: [f32; 4],
    north: [f32; 4],
    colors: [f32; 4],
    reef: [f32; 4],
    origin: [f32; 4],
}

pub struct Region {
    uniform: wgpu::Buffer,
    colors: wgpu::TextureView,
    reef: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

pub fn metres_per_degree(latitude: f64) -> (f64, f64) {
    (
        METRES_PER_LONGITUDE_DEGREE * latitude.to_radians().cos().max(0.05),
        METRES_PER_LATITUDE_DEGREE,
    )
}

pub fn offset_in_region_m(eye: Geodetic) -> [f32; 2] {
    let (east, north) = metres_per_degree(eye.latitude_deg);
    [
        ((eye.longitude_deg - COLOR_BOUNDS[0]) * east).rem_euclid(NOISE_PERIOD_M) as f32,
        ((eye.latitude_deg - COLOR_BOUNDS[1]) * north).rem_euclid(NOISE_PERIOD_M) as f32,
    ]
}

fn frame(bounds: [f64; 4], eye: Geodetic) -> [f32; 4] {
    let [west, south, east, north] = bounds;
    let (longitude_m, latitude_m) = metres_per_degree(eye.latitude_deg);
    [
        ((eye.longitude_deg - west) / (east - west)) as f32,
        ((north - eye.latitude_deg) / (north - south)) as f32,
        (1.0 / ((east - west) * longitude_m)) as f32,
        (1.0 / ((north - south) * latitude_m)) as f32,
    ]
}

fn texture(gpu: &Gpu, bytes: &[u8], format: wgpu::TextureFormat) -> wgpu::TextureView {
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .expect("embedded water map");
    let size = reader.output_buffer_size().expect("water map size");
    let mut pixels = vec![0; size];
    let info = reader.next_frame(&mut pixels).expect("embedded water map");
    gpu.device
        .create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("water map"),
                size: wgpu::Extent3d {
                    width: info.width,
                    height: info.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &pixels,
        )
        .create_view(&Default::default())
}

impl Region {
    pub fn new(gpu: &Gpu) -> Self {
        Self {
            uniform: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("water region"),
                size: size_of::<Uniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            colors: texture(gpu, COLOR_MAP, wgpu::TextureFormat::Rgba8Unorm),
            reef: texture(gpu, REEF_MAP, wgpu::TextureFormat::R8Unorm),
            sampler: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("water region"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    pub fn write(&self, gpu: &Gpu, eye: Geodetic, eye_above_sea_m: f64, near_radius_m: f64) {
        let axes = eye.enu_frame();
        let [east_m, north_m] = offset_in_region_m(eye);
        let uniform = Uniform {
            east: axes.east.as_vec3().extend(eye_above_sea_m as f32).into(),
            north: axes.north.as_vec3().extend(near_radius_m as f32).into(),
            colors: frame(COLOR_BOUNDS, eye),
            reef: frame(REEF_BOUNDS, eye),
            origin: [east_m, north_m, 0.0, 0.0],
        };
        gpu.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    pub fn layout_entries() -> [wgpu::BindGroupLayoutEntry; 4] {
        let visibility = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let map = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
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
            entry(4, map),
            entry(5, map),
            entry(
                6,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ]
    }

    pub fn bind_entries(&self) -> [wgpu::BindGroupEntry<'_>; 4] {
        [
            wgpu::BindGroupEntry {
                binding: 3,
                resource: self.uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&self.colors),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(&self.reef),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::Sampler(&self.sampler),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(bytes: &[u8]) -> (png::OutputInfo, Vec<u8>) {
        let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
        let mut found = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut found).unwrap();
        (info, found)
    }

    fn color_at(latitude: f64, longitude: f64) -> [u8; 4] {
        let (info, found) = pixels(COLOR_MAP);
        let [u, v, ..] = frame(COLOR_BOUNDS, Geodetic::new(latitude, longitude, 0.0));
        let column = (u * info.width as f32) as usize;
        let row = (v * info.height as f32) as usize;
        let start = (row * info.width as usize + column) * 4;
        found[start..start + 4].try_into().unwrap()
    }

    #[test]
    fn harbour_is_sheltered_and_greener_than_the_open_sea() {
        let harbour = color_at(-8.0635, -34.8702);
        let offshore = color_at(-8.12, -34.76);
        assert!(harbour[3] < 40, "{harbour:?}");
        assert!(offshore[3] > 215, "{offshore:?}");
        assert!(harbour[1] > harbour[2], "{harbour:?}");
        assert!(offshore[2] > offshore[1], "{offshore:?}");
        let timbo_mouth = color_at(-7.8400, -34.8420);
        assert!(timbo_mouth[1] > timbo_mouth[2], "{timbo_mouth:?}");
    }

    #[test]
    fn region_coordinates_follow_the_eye() {
        let eye = Geodetic::new(COLOR_BOUNDS[3], COLOR_BOUNDS[0], 0.0);
        let [u, v, du, dv] = frame(COLOR_BOUNDS, eye);
        assert_eq!((u, v), (0.0, 0.0));
        assert!((1.0 / du - 61_774.0).abs() < 100.0, "{du}");
        assert!((1.0 / dv - 61_921.0).abs() < 100.0, "{dv}");
    }
}
