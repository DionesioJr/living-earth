use bytemuck::Zeroable;
use glam::{DVec3, Vec4};

use super::pipelines::module;
use super::shade::{CloudShade, SHADE_SIZE};
use super::uniform::{ShadeUniform, Uniform};
use crate::renderer::Gpu;

const SLICES: u32 = 8;
const KEPT_SECONDS: f64 = 4.0;
const KEPT_REACH_PART: f64 = 0.01;
const LOST_REACH_PART: f64 = 0.25;
const LOST_SECONDS: f64 = 120.0;
const SAME_SUN: f64 = 0.999_999;
const NEAR_SUN: f64 = 0.999;

#[derive(Clone, Copy)]
pub struct Anchor {
    pub eye: DVec3,
    pub seconds: f64,
    pub wind_m_s: DVec3,
    pub sun: DVec3,
    pub exaggeration: f64,
    pub shade: ShadeUniform,
}

impl Anchor {
    fn reach(&self) -> f64 {
        f64::from(self.shade.east.w)
    }

    pub fn still_holds(&self, wanted: &Anchor) -> bool {
        self.eye.distance(wanted.eye) <= self.reach() * KEPT_REACH_PART
            && (self.reach() - wanted.reach()).abs() <= self.reach() * 0.1
            && self.exaggeration == wanted.exaggeration
            && (self.seconds - wanted.seconds).abs() < KEPT_SECONDS
            && self.sun.dot(wanted.sun) > SAME_SUN
    }

    pub fn is_lost(&self, wanted: &Anchor) -> bool {
        self.eye.distance(wanted.eye) > self.reach() * LOST_REACH_PART
            || self.exaggeration != wanted.exaggeration
            || (self.seconds - wanted.seconds).abs() > LOST_SECONDS
            || self.sun.dot(wanted.sun) < NEAR_SUN
    }

    fn shade_from(&self, wanted: &Anchor) -> ShadeUniform {
        let blown = self.wind_m_s * (wanted.seconds - self.seconds);
        ShadeUniform {
            offset: (wanted.eye - self.eye - blown).as_vec3().extend(0.0),
            ..self.shade
        }
    }
}

struct Pending {
    anchor: Anchor,
    slice: u32,
}

pub struct ShadowPass {
    pipeline: wgpu::ComputePipeline,
    empty: wgpu::BindGroup,
    pub uniform: wgpu::Buffer,
    scratch: wgpu::Texture,
    pub scratch_view: wgpu::TextureView,
    current: Option<Anchor>,
    pending: Option<Pending>,
    encoded: Uniform,
}

impl ShadowPass {
    pub fn new(
        device: &wgpu::Device,
        field_layout: &wgpu::BindGroupLayout,
        sources: &[&str],
    ) -> Self {
        let empty_layout = super::pipelines::layout(device, &[]);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cloud shade"),
            bind_group_layouts: &[Some(&empty_layout), Some(field_layout)],
            immediate_size: 0,
        });
        let shader = module(device, sources);
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("cloud shade"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("shade_main"),
            compilation_options: Default::default(),
            cache: crate::startup::cache::get(),
        });
        let empty = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud shade"),
            layout: &empty_layout,
            entries: &[],
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cloud shade field"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let scratch = super::shade::map(
            device,
            wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        );
        let scratch_view = scratch.create_view(&Default::default());
        Self {
            pipeline,
            empty,
            uniform,
            scratch,
            scratch_view,
            current: None,
            pending: None,
            encoded: Uniform::zeroed(),
        }
    }

    pub fn clear(&mut self, gpu: &Gpu, shade: &CloudShade) {
        self.current = None;
        self.pending = None;
        let off = ShadeUniform::zeroed();
        gpu.queue
            .write_buffer(&shade.uniform, 0, bytemuck::bytes_of(&off));
    }

    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        shade: &CloudShade,
        (wanted, field): (Anchor, Uniform),
        group: &wgpu::BindGroup,
    ) {
        if wanted.shade.up.w <= 0.0 {
            self.clear(gpu, shade);
            return;
        }
        let is_lost = self.current.is_none_or(|done| done.is_lost(&wanted));
        let is_stale = !self.current.is_some_and(|done| done.still_holds(&wanted));
        if is_lost || (is_stale && self.pending.is_none()) {
            self.encoded = field;
            self.pending = Some(Pending {
                anchor: wanted,
                slice: 0,
            });
        }
        if let Some(pending) = &mut self.pending {
            let slices = if is_lost { SLICES } else { 1 };
            let rows = SHADE_SIZE / SLICES;
            self.encoded.frame = Vec4::new(0.0, 0.0, 0.0, (pending.slice * rows) as f32);
            gpu.queue
                .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&self.encoded));
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.empty, &[]);
                pass.set_bind_group(1, group, &[]);
                pass.dispatch_workgroups(SHADE_SIZE / 8, rows * slices / 8, 1);
            }
            pending.slice += slices;
            if pending.slice >= SLICES {
                encoder.copy_texture_to_texture(
                    self.scratch.as_image_copy(),
                    shade.texture.as_image_copy(),
                    self.scratch.size(),
                );
                self.current = Some(pending.anchor);
                self.pending = None;
            }
        }
        if let Some(current) = self.current {
            gpu.queue.write_buffer(
                &shade.uniform,
                0,
                bytemuck::bytes_of(&current.shade_from(&wanted)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shadow_slides_with_the_wind_between_two_maps() {
        let anchor = Anchor {
            eye: DVec3::new(10.0, 0.0, 0.0),
            seconds: 100.0,
            wind_m_s: DVec3::new(-6.0, 2.0, 0.0),
            sun: DVec3::Z,
            exaggeration: 1.0,
            shade: ShadeUniform::zeroed(),
        };
        let later = Anchor {
            eye: DVec3::new(13.0, 0.0, 0.0),
            seconds: 102.0,
            ..anchor
        };
        let offset = anchor.shade_from(&later).offset;
        assert_eq!(offset.truncate(), glam::Vec3::new(15.0, -4.0, 0.0));
    }
}
