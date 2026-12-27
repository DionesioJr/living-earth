use std::mem::offset_of;

use bytemuck::Zeroable;
use glam::{DVec3, Vec4};
use wgpu::util::DeviceExt;

use super::{Globals, Gpu};
use crate::layers::sky::{AirInput, Light, LightUniform, air};

#[test]
fn globals_have_the_same_layout_in_rust_and_in_the_shaders() {
    let module = naga::front::wgsl::parse_str(include_str!("../shaders/globals.wgsl")).unwrap();
    let (span, members) = module
        .types
        .iter()
        .find_map(|(_, kind)| match &kind.inner {
            naga::TypeInner::Struct { members, span }
                if kind.name.as_deref() == Some("Globals") =>
            {
                Some((*span, members.clone()))
            }
            _ => None,
        })
        .unwrap();
    let offset = |name: &str| {
        members
            .iter()
            .find(|member| member.name.as_deref() == Some(name))
            .unwrap()
            .offset as usize
    };
    assert_eq!(span as usize, size_of::<Globals>());
    assert_eq!(offset("haze_color"), offset_of!(Globals, haze));
    assert_eq!(offset("air_extinction"), offset_of!(Globals, air));
    assert_eq!(offset("lamp_unit"), offset_of!(Globals, light));
    assert_eq!(offset("lamps"), offset_of!(Globals, lamps));
}

const PROBE: &str = "
@group(0) @binding(20) var<storage, read_write> found: array<f32>;
@compute @workgroup_size(1)
fn probe_main() {
    let climb = 1500.0;
    var places = array<vec3<f32>, 4>(
        vec3<f32>(0.0, 0.0, 500.0),
        vec3<f32>(0.0, 0.0, 2000.0),
        vec3<f32>(0.0, 0.0, 8000.0),
        vec3<f32>(climb, 0.0, sqrt(8000.0 * 8000.0 - climb * climb)),
    );
    for (var index = 0; index < 4; index += 1) {
        found[index] = haze_through(places[index]).g;
    }
}
";

fn through(gpu: &Gpu, eye_height_m: f64) -> [f32; 4] {
    let device = &gpu.device;
    let air = air(&AirInput {
        eye: DVec3::X * (6_378_137.0 + eye_height_m),
        height_m: eye_height_m,
        up: DVec3::X,
        forward: DVec3::Z,
        screen_up: DVec3::X,
        sun: DVec3::X,
        uses_real_sun: true,
        artificial_sun: DVec3::X,
        moon: -DVec3::X,
        moon_light: 0.0,
        exposure: 5.5,
        haze_density: 0.0,
        reach: Some(1.0),
    });
    let mut globals = Globals::zeroed();
    globals.local_up = Vec4::X;
    globals.air = air.uniform;
    globals.light = LightUniform::new(Light::default(), 0.0, eye_height_m, 0.0);
    let source = [
        include_str!("../shaders/globals.wgsl"),
        include_str!("../shaders/atmosphere.wgsl"),
        include_str!("../shaders/sky_view.wgsl"),
        PROBE,
    ]
    .join("\n");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("haze probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("haze probe"),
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
            size: size_of::<[f32; 4]>() as u64,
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
    bytemuck::pod_read_unaligned(&mapped)
}

#[test]
#[ignore = "needs a graphics card"]
fn haze_grows_with_distance_and_thins_with_height() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let gpu = pollster::block_on(Gpu::request(&instance, None)).unwrap().0;
    let [near, middle, far, climbing] = through(&gpu, 10.0);
    assert!(near > middle && middle > far, "{near} {middle} {far}");
    assert!(near > 0.9 && far < 0.7, "{near} {far}");
    assert!(climbing > far + 0.05, "{climbing} {far}");
    let from_above = through(&gpu, 1500.0);
    assert!(from_above[2] > far + 0.05, "{from_above:?} {far}");
}
