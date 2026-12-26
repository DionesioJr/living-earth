use bytemuck::Zeroable;
use earth_core::geodesy::Geodetic;
use glam::{DVec3, Vec4};

use super::CloudFrame;
use super::gpu::Textures;
use super::pipelines::{
    DEPTH, IMAGE_FORMAT, UNIFORM, entry, field_entries, image_view, layout, load_pass, module,
    screen_pipeline, texture_entry,
};
use super::shade::{CloudShade, SHADE_SIZE};
use super::uniform::{self, ShadeUniform, Uniform};
use crate::layers::PipelineFactory;
use crate::layers::sky::SkyLuts;
use crate::renderer::Gpu;

const SHADE_KEPT_S: f64 = 2.0;
const SAME_SUN: f64 = 0.999_999;
const NEAR_BOUNDS_DEG: f64 = 5.0;
const SPACE_ABOVE_M: f64 = 100_000.0;

pub struct CloudScene {
    pub sun: DVec3,
    pub uses_real_sun: bool,
    pub sea_level: f64,
    pub sea: f64,
    pub near: f64,
}

#[derive(Clone, Copy, PartialEq)]
struct Shaded {
    eye: DVec3,
    seconds: f64,
    sun: DVec3,
    exaggeration: f64,
}

impl Shaded {
    fn still_holds(&self, other: &Self) -> bool {
        self.eye == other.eye
            && self.exaggeration == other.exaggeration
            && (self.seconds - other.seconds).abs() < SHADE_KEPT_S
            && self.sun.dot(other.sun) > SAME_SUN
    }
}

struct Ready {
    shrink: u32,
}

pub struct CloudLayer {
    globals: wgpu::BindGroup,
    field_layout: wgpu::BindGroupLayout,
    shade_layout: wgpu::BindGroupLayout,
    composite_layout: wgpu::BindGroupLayout,
    march: wgpu::RenderPipeline,
    shade: wgpu::ComputePipeline,
    composite: wgpu::RenderPipeline,
    empty: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    composite_uniform: wgpu::Buffer,
    globals_buffer: wgpu::Buffer,
    textures: Option<Textures>,
    image: Option<((u32, u32), wgpu::TextureView)>,
    ready: Option<Ready>,
    shaded: Option<Shaded>,
}

impl CloudLayer {
    pub fn new(
        factory: &PipelineFactory,
        globals_buffer: &wgpu::Buffer,
        sky: &[wgpu::BindGroupEntry],
    ) -> Self {
        let device = factory.device;
        let mut global_entries = vec![entry(0, UNIFORM)];
        global_entries[0].visibility = wgpu::ShaderStages::FRAGMENT;
        global_entries.extend(SkyLuts::layout_entries());
        let globals_layout = layout(device, &global_entries);
        let mut bound = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: globals_buffer.as_entire_binding(),
        }];
        bound.extend(sky.iter().cloned());
        let globals = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("clouds"),
            layout: &globals_layout,
            entries: &bound,
        });

        let field_layout = layout(device, &field_entries(DEPTH));
        let storage = wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: wgpu::TextureFormat::Rgba8Unorm,
            view_dimension: wgpu::TextureViewDimension::D2,
        };
        let shade_layout = layout(device, &field_entries(storage));
        let mut composite_entries = vec![
            entry(0, UNIFORM),
            texture_entry(1, wgpu::TextureViewDimension::D2),
            entry(2, DEPTH),
            entry(3, UNIFORM),
        ];
        for item in &mut composite_entries {
            item.visibility = wgpu::ShaderStages::FRAGMENT;
        }
        composite_entries.extend(CloudShade::layout_entries());
        let composite_layout = layout(device, &composite_entries);

        let globals_source = include_str!("../../shaders/globals.wgsl");
        let field = include_str!("../../shaders/clouds_field.wgsl");
        let march_module = module(
            device,
            &[
                globals_source,
                include_str!("../../shaders/atmosphere.wgsl"),
                include_str!("../../shaders/sky_view.wgsl"),
                field,
                include_str!("../../shaders/clouds_march.wgsl"),
            ],
        );
        let march = screen_pipeline(
            device,
            &[Some(&globals_layout), Some(&field_layout)],
            &march_module,
            IMAGE_FORMAT.into(),
        );
        let composite_module = module(
            device,
            &[
                globals_source,
                include_str!("../../shaders/clouds_shadow.wgsl"),
                include_str!("../../shaders/clouds_composite.wgsl"),
            ],
        );
        let composite = screen_pipeline(
            device,
            &[Some(&composite_layout)],
            &composite_module,
            wgpu::ColorTargetState {
                format: factory.format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            },
        );

        let empty_layout = layout(device, &[]);
        let shade_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("cloud shade"),
                bind_group_layouts: &[Some(&empty_layout), Some(&shade_layout)],
                immediate_size: 0,
            });
        let shade_module = module(
            device,
            &[field, include_str!("../../shaders/clouds_shadow_map.wgsl")],
        );
        let shade = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("cloud shade"),
            layout: Some(&shade_pipeline_layout),
            module: &shade_module,
            entry_point: Some("shade_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let empty = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud shade"),
            layout: &empty_layout,
            entries: &[],
        });
        let buffer = |size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("clouds"),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            globals,
            field_layout,
            shade_layout,
            composite_layout,
            march,
            shade,
            composite,
            empty,
            uniform: buffer(size_of::<Uniform>()),
            composite_uniform: buffer(size_of::<[f32; 8]>()),
            globals_buffer: globals_buffer.clone(),
            textures: None,
            image: None,
            ready: None,
            shaded: None,
        }
    }

    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        shade: &CloudShade,
        frame: Option<&CloudFrame>,
        scene: &CloudScene,
    ) {
        self.ready = None;
        let Some(frame) = frame else {
            let off = ShadeUniform::zeroed();
            gpu.queue
                .write_buffer(&shade.uniform, 0, bytemuck::bytes_of(&off));
            return;
        };
        let textures = self
            .textures
            .get_or_insert_with(|| Textures::new(gpu, frame.sky));
        textures.load(gpu, frame.sky, [frame.moment.first, frame.moment.second]);

        let place = Geodetic::from_ecef(frame.eye);
        let reach = if place.height_m > SPACE_ABOVE_M {
            90.0
        } else {
            NEAR_BOUNDS_DEG
        };
        let mut bounds = [[f64::MAX, 0.0_f64]; 2];
        for maps in textures.loaded.iter().flatten() {
            let found = maps.bounds(
                place.latitude_deg,
                place.longitude_deg,
                reach,
                frame.exaggeration,
            );
            for (total, [bottom, top]) in bounds.iter_mut().zip(found) {
                if top > bottom {
                    *total = [total[0].min(bottom), total[1].max(top)];
                }
            }
        }
        let [low, middle] = bounds.map(|[bottom, top]| {
            if top > bottom {
                [bottom as f32, top as f32]
            } else {
                [0.0, 0.0]
            }
        });
        let shading = uniform::shade(frame.eye, scene.sun, scene.uses_real_sun, scene.sea_level);
        let mut encoded = Uniform {
            eye: uniform::eye_point(frame.eye),
            origin: uniform::noise_origin(frame.eye).extend(frame.moment.part as f32),
            bounds: Vec4::new(low[0], low[1], middle[0], middle[1]),
            world: Vec4::new(
                frame.exaggeration as f32,
                scene.sea_level as f32,
                scene.sea as f32,
                scene.near as f32,
            ),
            quality: uniform::quality(frame.detail),
            shade: shading,
            flow: [Vec4::ZERO; 3],
            shift: [Vec4::ZERO; 6],
        };
        encoded.drift(frame.seconds);
        gpu.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&encoded));
        gpu.queue
            .write_buffer(&shade.uniform, 0, bytemuck::bytes_of(&shading));
        let composite = [
            encoded.quality.w,
            scene.near as f32,
            scene.sea_level as f32,
            scene.sea as f32,
            place.height_m as f32,
            0.0,
            0.0,
            0.0,
        ];
        gpu.queue
            .write_buffer(&self.composite_uniform, 0, bytemuck::cast_slice(&composite));

        let group = self.field_group(
            gpu,
            &self.shade_layout,
            wgpu::BindingResource::TextureView(&shade.view),
        );
        let wanted = Shaded {
            eye: frame.eye,
            seconds: frame.seconds,
            sun: scene.sun,
            exaggeration: frame.exaggeration,
        };
        let is_current = self.shaded.is_some_and(|done| done.still_holds(&wanted));
        if shading.up.w > 0.0 && !is_current {
            self.shaded = Some(wanted);
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.shade);
            pass.set_bind_group(0, &self.empty, &[]);
            pass.set_bind_group(1, &group, &[]);
            pass.dispatch_workgroups(SHADE_SIZE / 8, SHADE_SIZE / 8, 1);
        }
        self.ready = Some(Ready {
            shrink: encoded.quality.w as u32,
        });
    }

    fn field_group(
        &self,
        gpu: &Gpu,
        layout: &wgpu::BindGroupLayout,
        last: wgpu::BindingResource,
    ) -> wgpu::BindGroup {
        let textures = self.textures.as_ref().expect("textures are loaded first");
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
            resource: last,
        });
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("clouds"),
            layout,
            entries: &entries,
        })
    }

    pub fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        shade: &CloudShade,
        depth: &wgpu::TextureView,
        (width, height): (u32, u32),
        target: &wgpu::TextureView,
    ) {
        let Some(ready) = &self.ready else {
            return;
        };
        let shrink = ready.shrink.max(1);
        let size = (width.div_ceil(shrink), height.div_ceil(shrink));
        let image = match self.image.take() {
            Some((known, view)) if known == size => view,
            _ => image_view(gpu, size),
        };
        let field = self.field_group(
            gpu,
            &self.field_layout,
            wgpu::BindingResource::TextureView(depth),
        );
        {
            let mut pass = load_pass(
                encoder,
                &image,
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            );
            pass.set_pipeline(&self.march);
            pass.set_bind_group(0, &self.globals, &[]);
            pass.set_bind_group(1, &field, &[]);
            pass.draw(0..3, 0..1);
        }
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: self.globals_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&image),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(depth),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: self.composite_uniform.as_entire_binding(),
            },
        ];
        entries.extend(shade.bind_entries());
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("clouds"),
            layout: &self.composite_layout,
            entries: &entries,
        });
        {
            let mut pass = load_pass(encoder, target, wgpu::LoadOp::Load);
            pass.set_pipeline(&self.composite);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.image = Some((size, image));
    }
}
