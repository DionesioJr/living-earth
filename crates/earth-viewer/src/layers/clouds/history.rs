use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec4};

use super::pipelines::{
    DISTANCE_FORMAT, IMAGE_FORMAT, UNIFORM, entry, image_view, layout, module, screen_pipeline,
    target_pass, texture_entry,
};
use crate::renderer::Gpu;

pub const CONVERGED_FRAMES: u32 = 64;
const OFFSETS: [[u32; 2]; 4] = [[0, 0], [1, 1], [1, 0], [0, 1]];
const STILL_DISTANCE_M: f64 = 0.02;
const STILL_SECONDS: f64 = 0.5;
const LOST_DISTANCE_M: f64 = 50_000.0;
const LOST_SECONDS: f64 = 120.0;
const SAME_DIRECTION: f32 = 0.999_999_9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: DVec3,
    pub view: [Vec4; 3],
    pub seconds: f64,
    pub look: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Lost,
    Still,
    Moving,
}

impl Camera {
    pub fn motion_since(&self, before: Option<&Camera>) -> Motion {
        let Some(before) = before else {
            return Motion::Lost;
        };
        let moved = self.eye.distance(before.eye);
        let passed = (self.seconds - before.seconds).abs();
        if before.look != self.look || moved > LOST_DISTANCE_M || passed > LOST_SECONDS {
            return Motion::Lost;
        }
        let is_aligned = self.view.iter().zip(before.view).all(|(now, then)| {
            now.truncate().normalize().dot(then.truncate().normalize()) > SAME_DIRECTION
                && (now.w - then.w).abs() < 1.0e-4
        });
        if is_aligned && moved < STILL_DISTANCE_M && passed < STILL_SECONDS {
            Motion::Still
        } else {
            Motion::Moving
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Resolve {
    now: [Vec4; 3],
    before: [Vec4; 3],
    moved: Vec4,
    state: Vec4,
}

struct Targets {
    size: (u32, u32),
    marched: wgpu::TextureView,
    distance: wgpu::TextureView,
    kept: [wgpu::TextureView; 2],
}

pub struct History {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    targets: Option<Targets>,
    before: Option<Camera>,
    frames: u32,
    latest: usize,
}

fn march_size((width, height): (u32, u32)) -> (u32, u32) {
    (width.div_ceil(2), height.div_ceil(2))
}

impl History {
    pub fn new(device: &wgpu::Device) -> Self {
        let mut entries = vec![
            entry(0, UNIFORM),
            texture_entry(1, wgpu::TextureViewDimension::D2),
            entry(
                2,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            texture_entry(3, wgpu::TextureViewDimension::D2),
            entry(
                4,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ];
        for item in &mut entries {
            item.visibility = wgpu::ShaderStages::FRAGMENT;
        }
        let layout = layout(device, &entries);
        let shader = module(device, &[include_str!("../../shaders/clouds_resolve.wgsl")]);
        let pipeline = screen_pipeline(device, &[Some(&layout)], &shader, &[IMAGE_FORMAT.into()]);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud history"),
            size: size_of::<Resolve>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cloud history"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline,
            layout,
            uniform,
            sampler,
            targets: None,
            before: None,
            frames: 0,
            latest: 0,
        }
    }

    pub fn restart(&mut self) {
        self.before = None;
    }

    pub fn is_converged(&self) -> bool {
        self.before.is_none() || self.frames >= CONVERGED_FRAMES
    }

    pub fn offset(&self) -> [u32; 2] {
        OFFSETS[self.frames as usize % OFFSETS.len()]
    }

    pub fn sample(&self) -> u32 {
        (self.frames / OFFSETS.len() as u32) % 64
    }

    pub fn prepare(&mut self, gpu: &Gpu, camera: Camera, size: (u32, u32)) {
        if self.targets.as_ref().is_none_or(|t| t.size != size) {
            let small = march_size(size);
            self.targets = Some(Targets {
                size,
                marched: image_view(gpu, small, IMAGE_FORMAT),
                distance: image_view(gpu, small, DISTANCE_FORMAT),
                kept: [(); 2].map(|()| image_view(gpu, size, IMAGE_FORMAT)),
            });
            self.before = None;
        }
        let motion = camera.motion_since(self.before.as_ref());
        self.frames = if motion == Motion::Lost {
            0
        } else {
            self.frames.wrapping_add(1).max(1)
        };
        let before = self.before.unwrap_or(camera);
        let offset = self.offset();
        let state = match motion {
            Motion::Lost => 0.0,
            Motion::Still => 1.0,
            Motion::Moving => 2.0,
        };
        let resolve = Resolve {
            now: camera.view,
            before: before.view,
            moved: (camera.eye - before.eye).as_vec3().extend(0.0),
            state: Vec4::new(
                offset[0] as f32,
                offset[1] as f32,
                self.frames as f32,
                state,
            ),
        };
        gpu.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&resolve));
        self.before = Some(camera);
    }

    pub fn marched(&self) -> Option<[&wgpu::TextureView; 2]> {
        self.targets
            .as_ref()
            .map(|targets| [&targets.marched, &targets.distance])
    }

    pub fn resolve(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder) {
        let Some(targets) = &self.targets else {
            return;
        };
        let next = 1 - self.latest;
        let views = [
            &targets.marched,
            &targets.distance,
            &targets.kept[self.latest],
        ];
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: self.uniform.as_entire_binding(),
        }];
        entries.extend(
            views
                .into_iter()
                .enumerate()
                .map(|(index, view)| wgpu::BindGroupEntry {
                    binding: index as u32 + 1,
                    resource: wgpu::BindingResource::TextureView(view),
                }),
        );
        entries.push(wgpu::BindGroupEntry {
            binding: 4,
            resource: wgpu::BindingResource::Sampler(&self.sampler),
        });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud history"),
            layout: &self.layout,
            entries: &entries,
        });
        let mut pass = target_pass(
            encoder,
            &[&targets.kept[next]],
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
        );
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        self.latest = next;
    }

    pub fn image(&self) -> Option<&wgpu::TextureView> {
        self.targets
            .as_ref()
            .map(|targets| &targets.kept[self.latest])
    }
}
