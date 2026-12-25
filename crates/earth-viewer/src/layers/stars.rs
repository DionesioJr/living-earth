use bytemuck::{Pod, Zeroable};
use earth_core::geodesy::Geodetic;
use earth_core::solar::{Body, SolarSystem};
use earth_core::stars::{StarCatalog, j2000_to_earth_fixed, limiting_magnitude};
use earth_core::time::Instant;
use glam::Vec3;

use super::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout, vertex_layout};
use crate::renderer::Gpu;

const DARK_SKY_LIMIT: f64 = 6.5;
const SECONDS_BETWEEN_REBUILDS: f64 = 365.25 * 86_400.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct StarVertex {
    direction: Vec3,
    magnitude: f32,
    color: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct StarView {
    axes: [Vec3; 3],
    limiting_magnitude: f32,
}

struct StarBuffers {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    built_for: Instant,
}

pub struct StarFrame<'a> {
    catalog: &'a StarCatalog,
    instant: Instant,
    limiting_magnitude: f64,
    visible: usize,
}

pub struct StarLayer {
    pipeline: wgpu::RenderPipeline,
    buffers: Option<StarBuffers>,
}

impl<'a> StarFrame<'a> {
    pub fn new(
        catalog: &'a StarCatalog,
        system: &SolarSystem,
        instant: Instant,
        eye: Geodetic,
        sky: f64,
        uses_real_sun: bool,
    ) -> Option<Self> {
        let up = eye.up();
        let altitude = |body| {
            up.dot(system.position(body).normalize())
                .asin()
                .to_degrees()
        };
        let from_ground = if uses_real_sun {
            limiting_magnitude(
                altitude(Body::Sun),
                altitude(Body::Moon),
                system.moon_illuminated_fraction(),
            )
        } else {
            limiting_magnitude(90.0, -90.0, 0.0)
        };
        let limit = DARK_SKY_LIMIT + (from_ground - DARK_SKY_LIMIT) * sky;
        let visible = catalog
            .stars
            .partition_point(|star| star.magnitude <= limit + 0.5);
        (visible > 0).then_some(Self {
            catalog,
            instant,
            limiting_magnitude: limit,
            visible,
        })
    }
}

impl StarLayer {
    pub fn new(factory: &PipelineFactory) -> Self {
        let star = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32, 2 => Unorm8x4];
        let view = wgpu::vertex_attr_array![
            3 => Float32x3, 4 => Float32x3, 5 => Float32x3, 6 => Float32
        ];
        Self {
            pipeline: factory.build(PipelineSpec {
                source: include_str!("../shaders/stars.wgsl"),
                uses_tiles: false,
                buffers: &[
                    Some(vertex_layout::<StarVertex>(&star)),
                    Some(instance_layout::<StarView>(&view)),
                ],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                surface: SurfaceKind::Overlay,
            }),
            buffers: None,
        }
    }

    pub fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass, frame: &StarFrame) {
        let elapsed = |buffers: &StarBuffers| {
            (buffers.built_for.unix_seconds - frame.instant.unix_seconds).abs()
        };
        let buffers = match self.buffers.take() {
            Some(buffers) if elapsed(&buffers) < SECONDS_BETWEEN_REBUILDS => buffers,
            _ => StarBuffers::new(gpu, frame),
        };
        let rotation = j2000_to_earth_fixed(frame.instant).as_mat3();
        let view = StarView {
            axes: [rotation.x_axis, rotation.y_axis, rotation.z_axis],
            limiting_magnitude: frame.limiting_magnitude as f32,
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, buffers.vertices.slice(..));
        pass.set_vertex_buffer(1, gpu.vertex_buffer(&[view]).slice(..));
        pass.set_index_buffer(buffers.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..frame.visible as u32 * 6, 0, 0..1);
        self.buffers = Some(buffers);
    }
}

impl StarBuffers {
    fn new(gpu: &Gpu, frame: &StarFrame) -> Self {
        let stars = &frame.catalog.stars;
        let vertices: Vec<StarVertex> = stars
            .iter()
            .flat_map(|star| {
                let [red, green, blue] = star.color().map(|value| (value * 255.0).round() as u8);
                [StarVertex {
                    direction: star.direction_at(frame.instant).as_vec3(),
                    magnitude: star.magnitude as f32,
                    color: [red, green, blue, 255],
                }; 4]
            })
            .collect();
        let indices: Vec<u32> = (0..stars.len() as u32)
            .flat_map(|star| [0, 1, 2, 2, 1, 3].map(|corner| star * 4 + corner))
            .collect();
        Self {
            vertices: gpu.vertex_buffer(&vertices),
            indices: gpu.index_buffer(&indices),
            built_for: frame.instant,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use earth_core::time::CivilTime;

    use super::*;

    fn visible(hour: u32, sky: f64, uses_real_sun: bool) -> usize {
        let data = std::env::var_os("EARTH_DATA").map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
            Into::into,
        );
        let catalog = StarCatalog::open(&data.join("stars")).unwrap().unwrap();
        let instant = Instant::from_civil(CivilTime {
            year: 2027,
            month: 1,
            day: 7,
            hour,
            minute: 0,
        });
        let system = SolarSystem::at(instant, 0);
        let recife = Geodetic::new(-8.05, -34.9, 10.0);
        StarFrame::new(&catalog, &system, instant, recife, sky, uses_real_sun)
            .map_or(0, |frame| frame.visible)
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn stars_appear_at_night_and_in_space_only() {
        assert_eq!(visible(15, 1.0, true), 0);
        assert_eq!(visible(3, 1.0, false), 0);
        assert!(visible(3, 1.0, true) > 8_000);
        assert!(visible(15, 0.0, true) > 8_000);
    }
}
