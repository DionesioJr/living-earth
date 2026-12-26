use earth_core::geodesy::Geodetic;
use glam::{DVec3, Vec4};

use super::CloudFrame;
use super::gpu::Textures;
use super::history::{Camera, History};
use super::pipelines::{
    DEPTH, DISTANCE_FORMAT, IMAGE_FORMAT, UNIFORM, entry, field_entries, layout, module,
    screen_pipeline, target_pass, texture_entry,
};
use super::shade::CloudShade;
use super::shadow_pass::{Anchor, ShadowPass};
use super::uniform::{self, Uniform};
use crate::layers::PipelineFactory;
use crate::layers::sky::SkyLuts;
use crate::renderer::Gpu;

const NEAR_BOUNDS_DEG: f64 = 5.0;
const SPACE_ABOVE_M: f64 = 100_000.0;

pub struct CloudScene {
    pub sun: DVec3,
    pub uses_real_sun: bool,
    pub sea_level: f64,
    pub sea: f64,
    pub near: f64,
    pub view: [Vec4; 3],
}

struct Ready {
    encoded: Uniform,
    camera: Camera,
    near: f64,
    sea_level: f64,
    sea: f64,
    height: f64,
}

pub struct CloudLayer {
    globals: wgpu::BindGroup,
    field_layout: wgpu::BindGroupLayout,
    shade_layout: wgpu::BindGroupLayout,
    composite_layout: wgpu::BindGroupLayout,
    march: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    composite_uniform: wgpu::Buffer,
    globals_buffer: wgpu::Buffer,
    textures: Option<Textures>,
    history: History,
    shadow: ShadowPass,
    ready: Option<Ready>,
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
        let layers = include_str!("../../shaders/clouds_layers.wgsl");
        let march_module = module(
            device,
            &[
                globals_source,
                include_str!("../../shaders/atmosphere.wgsl"),
                include_str!("../../shaders/sky_view.wgsl"),
                field,
                layers,
                include_str!("../../shaders/clouds_light.wgsl"),
                include_str!("../../shaders/clouds_march.wgsl"),
            ],
        );
        let march = screen_pipeline(
            device,
            &[Some(&globals_layout), Some(&field_layout)],
            &march_module,
            &[IMAGE_FORMAT.into(), DISTANCE_FORMAT.into()],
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
            &[wgpu::ColorTargetState {
                format: factory.format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            }],
        );

        let shadow = ShadowPass::new(
            device,
            &shade_layout,
            &[
                field,
                layers,
                include_str!("../../shaders/clouds_above.wgsl"),
                include_str!("../../shaders/clouds_shadow_map.wgsl"),
            ],
        );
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
            composite,
            uniform: buffer(size_of::<Uniform>()),
            composite_uniform: buffer(size_of::<[f32; 4]>()),
            globals_buffer: globals_buffer.clone(),
            textures: None,
            history: History::new(device),
            shadow,
            ready: None,
        }
    }

    pub fn is_converged(&self) -> bool {
        self.ready.is_none() || self.history.is_converged()
    }

    pub fn restart(&mut self) {
        self.history.restart();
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
            self.shadow.clear(gpu, shade);
            self.history.restart();
            return;
        };
        let textures = self
            .textures
            .get_or_insert_with(|| Textures::new(gpu, &frame.sky.noises));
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
            frame: Vec4::ZERO,
            image: Vec4::ZERO,
        };
        encoded.drift(frame.seconds);

        let group = self.field_group(
            gpu,
            &self.shade_layout,
            &self.shadow.uniform,
            wgpu::BindingResource::TextureView(&self.shadow.scratch_view),
        );
        let wanted = Anchor {
            eye: frame.eye,
            seconds: frame.seconds,
            wind_m_s: frame.low_wind(&place),
            sun: scene.sun,
            exaggeration: frame.exaggeration,
            shade: shading,
        };
        self.shadow
            .prepare(gpu, encoder, shade, (wanted, encoded), &group);
        self.ready = Some(Ready {
            encoded,
            camera: Camera {
                eye: frame.eye,
                view: scene.view,
                seconds: frame.seconds,
                look: frame.detail as u64,
            },
            near: scene.near,
            sea_level: scene.sea_level,
            sea: scene.sea,
            height: place.height_m,
        });
    }

    fn field_group(
        &self,
        gpu: &Gpu,
        layout: &wgpu::BindGroupLayout,
        uniform: &wgpu::Buffer,
        last: wgpu::BindingResource,
    ) -> wgpu::BindGroup {
        let textures = self.textures.as_ref().expect("textures are loaded first");
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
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
        if matches!(last, wgpu::BindingResource::TextureView(_))
            && std::ptr::eq(layout, &self.field_layout)
        {
            entries.push(wgpu::BindGroupEntry {
                binding: 12,
                resource: wgpu::BindingResource::TextureView(&textures.blue_view),
            });
        }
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
        let shrink = ready.encoded.quality.w.max(1.0) as u32;
        let size = (width.div_ceil(shrink), height.div_ceil(shrink));
        self.history.prepare(gpu, ready.camera, size);
        let [offset_x, offset_y] = self.history.offset();
        let mut encoded = ready.encoded;
        encoded.frame = Vec4::new(
            offset_x as f32,
            offset_y as f32,
            self.history.sample() as f32,
            0.0,
        );
        encoded.image = Vec4::new(size.0 as f32, size.1 as f32, 0.0, 0.0);
        gpu.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&encoded));
        let composite = [
            ready.near as f32,
            ready.sea_level as f32,
            ready.sea as f32,
            ready.height as f32,
        ];
        gpu.queue
            .write_buffer(&self.composite_uniform, 0, bytemuck::cast_slice(&composite));
        let field = self.field_group(
            gpu,
            &self.field_layout,
            &self.uniform,
            wgpu::BindingResource::TextureView(depth),
        );
        if let Some(marched) = self.history.marched() {
            let mut pass = target_pass(
                encoder,
                &marched,
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            );
            pass.set_pipeline(&self.march);
            pass.set_bind_group(0, &self.globals, &[]);
            pass.set_bind_group(1, &field, &[]);
            pass.draw(0..3, 0..1);
        }
        self.history.resolve(gpu, encoder);
        let Some(image) = self.history.image() else {
            return;
        };
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: self.globals_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(image),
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
        let mut pass = target_pass(encoder, &[target], wgpu::LoadOp::Load);
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}
