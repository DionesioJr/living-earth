use bytemuck::Zeroable;
use earth_core::city_details::PropKind;
use glam::{DVec3, Vec3, Vec4};
use wgpu::util::DeviceExt;

use super::{Globals, Gpu};
use crate::layers::lamps::{Lamp, LampUniform};
use crate::layers::sky::{Light, LightUniform};

const PROBE: &str = "
@group(0) @binding(20) var<storage, read_write> found: array<vec4<f32>, 3>;
@compute @workgroup_size(1)
fn probe_main() {
    let up = globals.local_up;
    let clear = sun_light(up, up) + sky_light(up, up);
    cloud_over = 1.0;
    let shaded = sky_light(up, up);
    cloud_over = 0.0;
    lit_place = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    found[0] = vec4<f32>(clear, lamps_on(up));
    found[1] = vec4<f32>(shaded, 0.0);
    found[2] = vec4<f32>(lamp_light(up, up), 0.0);
}
";

struct Found {
    clear: Vec3,
    lamps_on: f32,
    shaded: Vec3,
    lamp: Vec3,
}

fn probe(gpu: &Gpu, sun_sine: f64) -> Found {
    let device = &gpu.device;
    let eye = DVec3::X * 6_378_137.0;
    let post = Lamp {
        head: eye + DVec3::X * 7.0,
        kind: PropKind::Lamp,
    };
    let level = (1.0 - sun_sine * sun_sine).sqrt();
    let mut globals = Globals::zeroed();
    globals.local_up = Vec4::X;
    globals.sun_direction = Vec4::new(sun_sine as f32, 0.0, level as f32, 1.0);
    globals.moon = -Vec4::X;
    globals.light = LightUniform::new(Light::default(), 0.0, 10.0, 0.0);
    globals.lamps = LampUniform::gather([post].into_iter(), eye, DVec3::X, DVec3::Z, -0.5);
    let source = [include_str!("../shaders/globals.wgsl"), PROBE].join("\n");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("light probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("light probe"),
        layout: None,
        module: &module,
        entry_point: Some("probe_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::bytes_of(&globals),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let buffer = |usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size_of::<[[f32; 4]; 3]>() as u64,
            usage,
            mapped_at_creation: false,
        })
    };
    let found = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let read = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 20,
                resource: found.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&found, 0, &read, 0, read.size());
    gpu.queue.submit([encoder.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let mapped = read.slice(..).get_mapped_range().unwrap();
    let rows: [Vec4; 3] = bytemuck::pod_read_unaligned(&mapped);
    Found {
        clear: rows[0].truncate(),
        lamps_on: rows[0].w,
        shaded: rows[1].truncate(),
        lamp: rows[2].truncate(),
    }
}

fn luminance(color: Vec3) -> f32 {
    color.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

#[test]
#[ignore = "needs a graphics card"]
fn cloud_shade_at_noon_is_bright_and_neutral_and_lamps_only_work_at_night() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let gpu = pollster::block_on(Gpu::request(&instance, None)).unwrap().0;
    let noon = probe(&gpu, 0.98);
    let share = luminance(noon.shaded) / luminance(noon.clear);
    assert!((0.18..=0.4).contains(&share), "{share}");
    let tint = noon.shaded.z / noon.shaded.x;
    assert!((0.9..=1.15).contains(&tint), "{tint}");
    assert_eq!(noon.lamps_on, 0.0);
    assert_eq!(noon.lamp, Vec3::ZERO);
    let night = probe(&gpu, -0.4);
    assert_eq!(night.lamps_on, 1.0);
    assert!(luminance(night.lamp) > 0.0, "{}", night.lamp);
}
