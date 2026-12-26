use bytemuck::{Pod, Zeroable};
use earth_core::waves::WAVE_COUNT;
use earth_core::waves::{
    CASCADE_LENGTHS_M, OCEAN_SIZE, ocean_spectrum, pierson_moskowitz_significant_height_m,
    whitecap_fraction,
};
use glam::{Vec3, Vec4};
use wgpu::util::DeviceExt;

use super::region::Region;
use crate::renderer::Gpu;

const CASCADES: u32 = CASCADE_LENGTHS_M.len() as u32;
const SIDE: u32 = OCEAN_SIZE as u32;
const MIPS: u32 = SIDE.ilog2() + 1;
const CELLS: u64 = (OCEAN_SIZE * OCEAN_SIZE) as u64 * CASCADES as u64;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

#[derive(Clone, Copy, Default)]
pub struct Waves {
    pub vectors: [Vec4; WAVE_COUNT],
    pub amplitude_m: f32,
    pub sea: Option<SeaSurface>,
    pub time: f32,
}

impl Waves {
    pub fn wants_complete_sea(&self, sea: f64) -> bool {
        self.sea.is_some() && sea >= 1.0
    }
}

impl Waves {
    pub fn switched(self, is_on: bool) -> Self {
        Self {
            sea: self.sea.filter(|_| is_on),
            ..self
        }
    }
}

#[derive(Clone, Copy)]
pub struct SeaSurface {
    pub wind_speed_m_s: f32,
    pub wind_from_deg: f32,
    pub east: Vec3,
    pub north: Vec3,
    pub offsets: [[f32; 2]; CASCADE_LENGTHS_M.len()],
    pub elapsed: f32,
    pub cascades: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Simulation {
    lengths: [f32; 4],
    time: f32,
    elapsed: f32,
    padding: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct Shading {
    east: [f32; 4],
    north: [f32; 4],
    tiles: [[f32; 4]; CASCADE_LENGTHS_M.len()],
    foam: [f32; 4],
    motion: [f32; 4],
}

struct Step {
    pipeline: wgpu::ComputePipeline,
    group: wgpu::BindGroup,
}

pub struct Ocean {
    simulation: wgpu::Buffer,
    initial: wgpu::Buffer,
    shading: wgpu::Buffer,
    evolve: Step,
    rows: Step,
    columns: Step,
    assemble: Step,
    mips: Vec<Step>,
    pub layout: wgpu::BindGroupLayout,
    pub group: wgpu::BindGroup,
    wind: Option<(f32, f32)>,
    crest_compression: f32,
}

impl Ocean {
    pub fn new(gpu: &Gpu, region: &Region) -> Self {
        let device = &gpu.device;
        let module =
            device.create_shader_module(wgpu::include_wgsl!("../../shaders/ocean_fft.wgsl"));
        let uniform = |size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ocean uniform"),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let storage = |size: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ocean storage"),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let simulation = uniform(size_of::<Simulation>());
        let shading = uniform(size_of::<Shading>());
        let initial = storage(CELLS * 16);
        let field = storage(CELLS * 32);
        let folding = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ocean folding"),
            contents: bytemuck::cast_slice(&vec![10.0_f32; CELLS as usize]),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ocean maps"),
            size: wgpu::Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: CASCADES,
            },
            mip_level_count: MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let level = |mip: u32| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: mip,
                mip_level_count: Some(1),
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        let step = |entry: &str, resources: &[(u32, wgpu::BindingResource)]| {
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("ocean"),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: crate::startup::cache::get(),
            });
            let entries: Vec<_> = resources
                .iter()
                .map(|(binding, resource)| wgpu::BindGroupEntry {
                    binding: *binding,
                    resource: resource.clone(),
                })
                .collect();
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ocean"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            Step { pipeline, group }
        };
        let finest = level(0);
        let evolve = step(
            "evolve",
            &[
                (0, simulation.as_entire_binding()),
                (1, initial.as_entire_binding()),
                (2, field.as_entire_binding()),
            ],
        );
        let rows = step("rows", &[(2, field.as_entire_binding())]);
        let columns = step("columns", &[(2, field.as_entire_binding())]);
        let assemble = step(
            "assemble",
            &[
                (0, simulation.as_entire_binding()),
                (2, field.as_entire_binding()),
                (3, folding.as_entire_binding()),
                (4, wgpu::BindingResource::TextureView(&finest)),
            ],
        );
        let mips = (1..MIPS)
            .map(|mip| {
                step(
                    "downsample",
                    &[
                        (4, wgpu::BindingResource::TextureView(&level(mip))),
                        (5, wgpu::BindingResource::TextureView(&level(mip - 1))),
                    ],
                )
            })
            .collect();
        let (layout, group) = shading_group(device, &shading, &texture, region);
        Self {
            simulation,
            initial,
            shading,
            evolve,
            rows,
            columns,
            assemble,
            mips,
            layout,
            group,
            wind: None,
            crest_compression: 0.0,
        }
    }

    pub fn prepare(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, waves: &Waves) {
        let Some(sea) = waves.sea else {
            gpu.queue
                .write_buffer(&self.shading, 0, bytemuck::bytes_of(&Shading::default()));
            return;
        };
        let wind = (sea.wind_speed_m_s, sea.wind_from_deg);
        if self.wind != Some(wind) {
            let spectrum = ocean_spectrum(f64::from(wind.0), f64::from(wind.1));
            gpu.queue
                .write_buffer(&self.initial, 0, bytemuck::cast_slice(&spectrum.cells));
            self.crest_compression = spectrum.crest_compression as f32;
            self.wind = Some(wind);
        }
        let mut lengths = [1.0; 4];
        for (slot, length) in lengths.iter_mut().zip(CASCADE_LENGTHS_M) {
            *slot = length as f32;
        }
        let simulation = Simulation {
            lengths,
            time: waves.time,
            elapsed: sea.elapsed,
            padding: [0.0; 2],
        };
        gpu.queue
            .write_buffer(&self.simulation, 0, bytemuck::bytes_of(&simulation));
        gpu.queue.write_buffer(
            &self.shading,
            0,
            bytemuck::bytes_of(&self.shading_of(&sea, waves.time)),
        );
        let mut pass = encoder.begin_compute_pass(&Default::default());
        let tiles = SIDE / 8;
        for (step, x, y, z) in [
            (&self.evolve, tiles, tiles, sea.cascades),
            (&self.rows, SIDE, sea.cascades, 1),
            (&self.columns, SIDE, sea.cascades, 1),
            (&self.assemble, tiles, tiles, sea.cascades),
        ] {
            pass.set_pipeline(&step.pipeline);
            pass.set_bind_group(0, &step.group, &[]);
            pass.dispatch_workgroups(x, y, z);
        }
        for (mip, step) in (1..).zip(&self.mips) {
            let groups = (SIDE >> mip).div_ceil(8);
            pass.set_pipeline(&step.pipeline);
            pass.set_bind_group(0, &step.group, &[]);
            pass.dispatch_workgroups(groups, groups, sea.cascades);
        }
    }

    fn shading_of(&self, sea: &SeaSurface, time: f32) -> Shading {
        let speed = f64::from(sea.wind_speed_m_s);
        let height = pierson_moskowitz_significant_height_m(speed) as f32;
        let coverage = whitecap_fraction(speed);
        let spread = self.crest_compression.max(1.0e-4);
        let threshold = 1.0 - normal_quantile(coverage.max(1.0e-6)) as f32 * spread;
        let mut tiles = [[0.0; 4]; CASCADE_LENGTHS_M.len()];
        for (index, tile) in tiles.iter_mut().enumerate() {
            let [east, north] = sea.offsets[index];
            let is_simulated = (index as u32) < sea.cascades;
            *tile = [
                east,
                north,
                CASCADE_LENGTHS_M[index] as f32,
                f32::from(u8::from(is_simulated)),
            ];
        }
        Shading {
            east: sea.east.extend(sea.wind_speed_m_s).into(),
            north: sea.north.extend(height).into(),
            tiles,
            foam: [threshold, spread, coverage as f32, 1.0],
            motion: [time, 0.0, 0.0, 0.0],
        }
    }
}

fn normal_quantile(upper_tail: f64) -> f64 {
    let t = (-2.0 * upper_tail.ln()).sqrt();
    t - (2.515_517 + 0.802_853 * t + 0.010_328 * t * t)
        / (1.0 + 1.432_788 * t + 0.189_269 * t * t + 0.001_308 * t * t * t)
}

fn shading_group(
    device: &wgpu::Device,
    shading: &wgpu::Buffer,
    texture: &wgpu::Texture,
    region: &Region,
) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty,
        count: None,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sea surface"),
        entries: &[
            &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ][..],
            &Region::layout_entries(),
        ]
        .concat(),
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("sea surface"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: 8,
        ..Default::default()
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sea surface"),
        layout: &layout,
        entries: &[
            &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: shading.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ][..],
            &region.bind_entries(),
        ]
        .concat(),
    });
    (layout, group)
}
