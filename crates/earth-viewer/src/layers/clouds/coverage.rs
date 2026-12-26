use bytemuck::Zeroable;
use earth_core::geodesy::Geodetic;
use earth_core::weather::clouds::{Column, Layer};
use glam::{DVec3, Vec4};

use super::Noises;
use super::gpu::Textures;
use super::maps::{COVER_SIZE, StepMaps, WIND_SIZE, texel};
use super::pipelines::{field_entries, layout, module};
use super::uniform::{self, Uniform};
use crate::renderer::Gpu;

const SIDE: u32 = 256;
const FOOTPRINT_M: f32 = 60.0;
const COVERS: [f64; 4] = [0.1, 0.25, 0.5, 0.75];
const ALLOWED_ERROR: f64 = 0.05;

const PROBE_SOURCE: &str = "
@group(1) @binding(11) var<storage, read_write> found: array<f32>;

@compute @workgroup_size(8, 8)
fn cover_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let level = (vec2<f32>(id.xy) - 128.0) * 1875.0;
    let drop = dot(level, level) / (2.0 * EARTH_RADIUS);
    let ground = clouds.east.xyz * level.x + clouds.north.xyz * level.y - clouds.up.xyz * drop;
    let layer = u32(clouds.frame.x);
    let footprint = clouds.frame.y;
    var depth = 0.0;
    if layer == HIGH {
        depth = high_depth_toward(ground, clouds.up.xyz, 0.0, footprint);
    } else {
        let probe = place_of(ground);
        let sky = sky_at(probe);
        let step = sky.thickness[layer] / 40.0;
        for (var sample = 0u; sample < 40u; sample += 1u) {
            let height = sky.base[layer] + (f32(sample) + 0.5) * step;
            let point = ground + probe.up * height;
            depth += layer_extinction(layer, point, probe, sky, height, footprint, ERODED) * step;
        }
    }
    found[id.y * 256u + id.x] = depth;
}
";

#[derive(Clone, Copy)]
struct Kind {
    name: &'static str,
    layer: u32,
    form: f64,
    base_m: f64,
    thickness_m: f64,
}

const fn kind(name: &'static str, layer: u32, form: f64, base_m: f64, thickness_m: f64) -> Kind {
    Kind {
        name,
        layer,
        form,
        base_m,
        thickness_m,
    }
}

const KINDS: [Kind; 8] = [
    kind("estratos", 0, 0.0, 500.0, 400.0),
    kind("estratocúmulos", 0, 1.0 / 3.0, 900.0, 500.0),
    kind("cúmulos", 0, 2.0 / 3.0, 900.0, 1200.0),
    kind("altocúmulos", 1, 0.0, 4500.0, 350.0),
    kind("altostratos", 1, 1.0, 4500.0, 1400.0),
    kind("cirros", 2, 0.0, 10_000.0, 800.0),
    kind("cirrocúmulos", 2, 0.5, 10_000.0, 800.0),
    kind("cirrostratos", 2, 1.0, 10_000.0, 800.0),
];

fn sky_of(kind: Kind, cover: f64) -> Column {
    let layer = |wanted: u32, base_m: f64| {
        let is_wanted = wanted == kind.layer;
        Layer {
            cover: if is_wanted { cover } else { 0.0 },
            base_m: if is_wanted { kind.base_m } else { base_m },
            top_m: if is_wanted {
                kind.base_m + kind.thickness_m
            } else {
                base_m + 500.0
            },
            form: if is_wanted { kind.form } else { 0.0 },
        }
    };
    Column {
        low: layer(0, 900.0),
        middle: layer(1, 4_500.0),
        high: layer(2, 10_000.0),
        darkness: 0.0,
    }
}

fn uniform_maps(sky: &Column, step: usize) -> StepMaps {
    let [cover, shape, form] = texel(sky);
    let cells = COVER_SIZE.0 * COVER_SIZE.1;
    let winds = vec![[128, 128, 128, 128]; WIND_SIZE.0 * WIND_SIZE.1];
    StepMaps {
        step,
        cover: vec![cover; cells],
        shape: vec![shape; cells],
        form: vec![form; cells],
        wind: winds.clone(),
        upper_wind: vec![[128, 128, 0, 0]; WIND_SIZE.0 * WIND_SIZE.1],
    }
}

struct Probe {
    gpu: Gpu,
    textures: Textures,
    pipeline: wgpu::ComputePipeline,
    field_layout: wgpu::BindGroupLayout,
    empty: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    found: wgpu::Buffer,
    copy: wgpu::Buffer,
}

impl Probe {
    fn open() -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let gpu = pollster::block_on(Gpu::request(&instance, None)).unwrap().0;
        let textures = Textures::new(&gpu, &Noises::generate());
        let device = &gpu.device;
        let storage = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: false },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let field_layout = layout(device, &field_entries(storage));
        let empty_layout = layout(device, &[]);
        let shader = module(
            device,
            &[
                include_str!("../../shaders/clouds_field.wgsl"),
                include_str!("../../shaders/clouds_layers.wgsl"),
                include_str!("../../shaders/clouds_above.wgsl"),
                PROBE_SOURCE,
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&empty_layout), Some(&field_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cover_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let empty = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &empty_layout,
            entries: &[],
        });
        let buffer = |size: u64, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let bytes = u64::from(SIDE * SIDE) * 4;
        let uniform = buffer(
            size_of::<Uniform>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let found = buffer(
            bytes,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        );
        let copy = buffer(
            bytes,
            wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        );
        Self {
            gpu,
            textures,
            pipeline,
            field_layout,
            empty,
            uniform,
            found,
            copy,
        }
    }

    fn covered(&self, kind: Kind, cover: f64) -> f64 {
        let sky = sky_of(kind, cover);
        for layer in 0..2 {
            self.textures
                .write(&self.gpu, layer, &uniform_maps(&sky, layer));
        }
        let eye = Geodetic::new(-8.0, -35.0, 0.0).to_ecef();
        let up: DVec3 = Geodetic::new(-8.0, -35.0, 0.0).up();
        let mut encoded = Uniform {
            eye: uniform::eye_point(eye),
            origin: uniform::noise_origin(eye).extend(0.0),
            bounds: Vec4::new(0.0, 16_000.0, 0.0, 16_000.0),
            world: Vec4::new(1.0, 0.0, 0.0, 1.0),
            quality: uniform::quality(super::CloudDetail::Complete),
            shade: uniform::shade(eye, up, true, 0.0),
            frame: Vec4::new(kind.layer as f32, FOOTPRINT_M, 0.0, 0.0),
            ..Uniform::zeroed()
        };
        encoded.drift(12_345.0);
        self.gpu
            .queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&encoded));

        let textures = &self.textures;
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: self.uniform.as_entire_binding(),
        }];
        let views = textures.step_views.iter().chain(&textures.noise_views);
        entries.extend(views.enumerate().map(|(index, view)| wgpu::BindGroupEntry {
            binding: index as u32 + 1,
            resource: wgpu::BindingResource::TextureView(view),
        }));
        entries.push(wgpu::BindGroupEntry {
            binding: 10,
            resource: wgpu::BindingResource::Sampler(&textures.sampler),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 11,
            resource: self.found.as_entire_binding(),
        });
        let group = self
            .gpu
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.field_layout,
                entries: &entries,
            });
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.empty, &[]);
            pass.set_bind_group(1, &group, &[]);
            pass.dispatch_workgroups(SIDE / 8, SIDE / 8, 1);
        }
        encoder.copy_buffer_to_buffer(&self.found, 0, &self.copy, 0, self.found.size());
        self.gpu.queue.submit([encoder.finish()]);
        let slice = self.copy.slice(..);
        slice.map_async(wgpu::MapMode::Read, |result| result.unwrap());
        self.gpu
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let seen = if kind.layer == 2 { 0.1 } else { 0.2 };
        let fraction = {
            let data = slice.get_mapped_range().unwrap();
            let depths: &[f32] = bytemuck::cast_slice(&data);
            let inside = depths
                .iter()
                .filter(|depth| 1.0 - (-**depth).exp() > seen)
                .count();
            inside as f64 / depths.len() as f64
        };
        self.copy.unmap();
        fraction
    }
}

fn input_for(curve: &[(f64, f64)], wanted: f64) -> f64 {
    let after = curve
        .iter()
        .position(|(_, seen)| *seen >= wanted)
        .unwrap_or(curve.len() - 1)
        .max(1);
    let ((low, below), (high, above)) = (curve[after - 1], curve[after]);
    low + (high - low) * ((wanted - below) / (above - below).max(1.0e-9)).clamp(0.0, 1.0)
}

#[test]
#[ignore = "usa a placa de vídeo"]
fn covered_fraction_seen_from_above_follows_the_data() {
    let probe = Probe::open();
    let calibrating = std::env::var_os("CLOUD_CALIBRATE").is_some();
    let mut failures = Vec::new();
    for kind in KINDS {
        if calibrating {
            let curve: Vec<(f64, f64)> = (0..=25)
                .map(|step| f64::from(step) / 25.0)
                .map(|input| {
                    let seen = if input < 0.02 {
                        0.0
                    } else {
                        probe.covered(kind, input)
                    };
                    (input, seen)
                })
                .collect();
            let table = COVERS.map(|cover| input_for(&curve, cover));
            println!("{}: {table:.3?} máximo {:.3}", kind.name, curve[25].1);
            continue;
        }
        for cover in COVERS {
            let seen = probe.covered(kind, cover);
            println!("{}: dado {cover} visto {seen:.3}", kind.name);
            if (seen - cover).abs() > ALLOWED_ERROR {
                failures.push(format!("{} {cover}: {seen:.3}", kind.name));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
