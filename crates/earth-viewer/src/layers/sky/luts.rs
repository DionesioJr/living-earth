use bytemuck::{Pod, Zeroable};

use crate::renderer::Gpu;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const TRANSMITTANCE_SIZE: [u32; 2] = [256, 64];
const MULTIPLE_SIZE: [u32; 2] = [32, 32];
const SKY_SIZE: [u32; 2] = [192, 108];
const HAZE_BYTES: u64 = 16;
const COPIED_HAZE_BYTES: u64 = 12;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct LutParams {
    pub radius: f32,
    pub sun_cosine: f32,
    pub moon_cosine: f32,
    pub exposure: f32,
    pub forward_sun: f32,
    pub forward_moon: f32,
    pub moon_strength: f32,
    pub padding: f32,
}

#[derive(Clone)]
pub struct SkyLuts {
    sky_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    transmittance: wgpu::TextureView,
    multiple: wgpu::TextureView,
    params: wgpu::Buffer,
    haze: wgpu::Buffer,
    constant_passes: Vec<(wgpu::ComputePipeline, wgpu::BindGroup, [u32; 2])>,
    sky_pass: (wgpu::ComputePipeline, wgpu::BindGroup),
    haze_pass: (wgpu::ComputePipeline, wgpu::BindGroup),
    computed: Option<LutParams>,
}

impl LutParams {
    fn draws_same_sky(&self, other: &Self) -> bool {
        let height = |params: &Self| params.radius - 6360.0;
        (height(self) - height(other)).abs() <= 0.001 + 0.01 * height(other)
            && (self.sun_cosine - other.sun_cosine).abs() < 0.001
            && (self.moon_cosine - other.moon_cosine).abs() < 0.005
            && (self.moon_strength > 0.0) == (other.moon_strength > 0.0)
    }
}

impl SkyLuts {
    pub fn new(device: &wgpu::Device) -> Self {
        let texture = |size: [u32; 2], layers| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("sky lookup"),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: layers,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    texture_binding_view_dimension: None,
                    format: FORMAT,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::STORAGE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(if layers > 1 {
                        wgpu::TextureViewDimension::D2Array
                    } else {
                        wgpu::TextureViewDimension::D2
                    }),
                    ..Default::default()
                })
        };
        let transmittance = texture(TRANSMITTANCE_SIZE, 1);
        let multiple = texture(MULTIPLE_SIZE, 1);
        let sky_view = texture(SKY_SIZE, 2);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sky lookup"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let buffer = |size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("sky lookup"),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let params = buffer(
            size_of::<LutParams>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let haze = buffer(
            HAZE_BYTES,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky lookup"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../../shaders/atmosphere.wgsl"),
                    include_str!("../../shaders/atmosphere_luts.wgsl")
                )
                .into(),
            ),
        });
        let pass = |entry: &str, bound: &[(u32, wgpu::BindingResource)]| {
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("sky lookup"),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: crate::startup::cache::get(),
            });
            let entries: Vec<_> = bound
                .iter()
                .map(|(binding, resource)| wgpu::BindGroupEntry {
                    binding: *binding,
                    resource: resource.clone(),
                })
                .collect();
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("sky lookup"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            (pipeline, group)
        };
        let view = wgpu::BindingResource::TextureView;
        let linear = || wgpu::BindingResource::Sampler(&sampler);
        let constant = |(pipeline, group), size| (pipeline, group, size);
        let constant_passes = vec![
            constant(
                pass("transmittance_main", &[(5, view(&transmittance))]),
                TRANSMITTANCE_SIZE,
            ),
            constant(
                pass(
                    "multiple_main",
                    &[
                        (1, linear()),
                        (2, view(&transmittance)),
                        (6, view(&multiple)),
                    ],
                ),
                MULTIPLE_SIZE,
            ),
        ];
        let sky_pass = pass(
            "sky_main",
            &[
                (0, params.as_entire_binding()),
                (1, linear()),
                (2, view(&transmittance)),
                (3, view(&multiple)),
                (7, view(&sky_view)),
            ],
        );
        let haze_pass = pass(
            "haze_main",
            &[
                (0, params.as_entire_binding()),
                (1, linear()),
                (4, view(&sky_view)),
                (8, haze.as_entire_binding()),
            ],
        );
        Self {
            sky_view,
            sampler,
            transmittance,
            multiple,
            params,
            haze,
            constant_passes,
            sky_pass,
            haze_pass,
            computed: None,
        }
    }

    pub fn layout_entries() -> [wgpu::BindGroupLayoutEntry; 4] {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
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
            entry(6, texture(wgpu::TextureViewDimension::D2Array)),
            entry(
                7,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(8, texture(wgpu::TextureViewDimension::D2)),
            entry(9, texture(wgpu::TextureViewDimension::D2)),
        ]
    }

    pub fn entries(&self) -> [wgpu::BindGroupEntry<'_>; 4] {
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        [
            entry(6, wgpu::BindingResource::TextureView(&self.sky_view)),
            entry(7, wgpu::BindingResource::Sampler(&self.sampler)),
            entry(8, wgpu::BindingResource::TextureView(&self.transmittance)),
            entry(9, wgpu::BindingResource::TextureView(&self.multiple)),
        ]
    }

    pub fn update(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        params: LutParams,
        globals: &wgpu::Buffer,
        haze_offset: u64,
    ) {
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        let stale = self
            .computed
            .is_none_or(|computed| !params.draws_same_sky(&computed));
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            if self.computed.is_none() {
                for (pipeline, group, size) in &self.constant_passes {
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, group, &[]);
                    pass.dispatch_workgroups(size[0].div_ceil(8), size[1].div_ceil(8), 1);
                }
            }
            if stale {
                let lights = if params.moon_strength > 0.0 { 2 } else { 1 };
                pass.set_pipeline(&self.sky_pass.0);
                pass.set_bind_group(0, &self.sky_pass.1, &[]);
                pass.dispatch_workgroups(SKY_SIZE[0].div_ceil(8), SKY_SIZE[1].div_ceil(8), lights);
                self.computed = Some(params);
            }
            pass.set_pipeline(&self.haze_pass.0);
            pass.set_bind_group(0, &self.haze_pass.1, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&self.haze, 0, globals, haze_offset, COPIED_HAZE_BYTES);
    }
}
