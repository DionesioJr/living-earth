use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};

use crate::layers::{PipelineFactory, PipelineSpec, SurfaceKind, instance_layout};
use crate::renderer::Gpu;

const MOST_QUERIES: usize = 4096;
const BYTES: u64 = MOST_QUERIES as u64 * 8;
const ROUNDS: usize = 3;
const MARGIN_M: f64 = 6.0;
const SECONDS_BEHIND: f64 = 0.35;
const EYE_CLEARANCE_M: f64 = 4.0;

static BLOCKS: AtomicU64 = AtomicU64::new(1);

pub fn new_block_id() -> u64 {
    BLOCKS.fetch_add(1, Ordering::Relaxed)
}

pub type Key = (u64, u32, u32);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BoxInstance {
    center: Vec3,
    east: Vec3,
    north: Vec3,
    up: Vec3,
}

#[derive(Clone, Copy)]
pub struct Volume {
    pub center: DVec3,
    pub half: [DVec3; 3],
}

struct Round {
    queries: wgpu::QuerySet,
    readable: wgpu::Buffer,
    keys: Vec<Key>,
    is_ready: Arc<AtomicBool>,
    number: u64,
}

pub struct HiddenCells {
    pipeline: wgpu::RenderPipeline,
    resolved: wgpu::Buffer,
    free: Vec<Round>,
    waiting: Vec<Round>,
    current: Option<Round>,
    asked: Vec<(Key, Volume)>,
    hidden: HashSet<Key>,
    normals: [DVec3; 5],
    eye: DVec3,
    margin_m: f64,
    began: Option<Instant>,
    number: u64,
    newest: u64,
}

impl HiddenCells {
    pub fn new(factory: &PipelineFactory, gpu: &Gpu) -> Self {
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x3
        ];
        let buffer = |usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("hidden cells"),
                size: BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            pipeline: factory.build(PipelineSpec {
                source: include_str!("../shaders/hidden.wgsl"),
                uses_tiles: false,
                buffers: &[Some(instance_layout::<BoxInstance>(&attributes))],
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                cull_mode: None,
                surface: SurfaceKind::Overlay,
            }),
            resolved: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            free: (0..ROUNDS)
                .map(|_| Round {
                    queries: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                        label: Some("hidden cells"),
                        ty: wgpu::QueryType::Occlusion,
                        count: MOST_QUERIES as u32,
                    }),
                    readable: buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                    keys: Vec::new(),
                    is_ready: Arc::default(),
                    number: 0,
                })
                .collect(),
            waiting: Vec::new(),
            current: None,
            asked: Vec::new(),
            hidden: HashSet::new(),
            normals: [DVec3::ZERO; 5],
            eye: DVec3::ZERO,
            margin_m: MARGIN_M,
            began: None,
            number: 0,
            newest: 0,
        }
    }

    pub fn begin(&mut self, gpu: &Gpu, eye: DVec3, normals: [DVec3; 5]) {
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        let (ready, waiting) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|round: &Round| round.is_ready.load(Ordering::Acquire));
        self.waiting = waiting;
        for round in ready {
            self.receive(round);
        }
        let elapsed = self
            .began
            .replace(Instant::now())
            .map_or(f64::INFINITY, |began| began.elapsed().as_secs_f64());
        let speed_m_s = eye.distance(self.eye) / elapsed.max(0.001);
        self.eye = eye;
        self.normals = normals;
        self.margin_m = MARGIN_M + speed_m_s * SECONDS_BEHIND;
        self.asked.clear();
        self.number += 1;
        self.current = self.free.pop();
    }

    fn receive(&mut self, round: Round) {
        if round.number > self.newest {
            self.newest = round.number;
            self.hidden.clear();
            if let Ok(bytes) = round.readable.slice(..).get_mapped_range() {
                let seen: Vec<u64> = bytemuck::pod_collect_to_vec(&bytes);
                self.hidden.extend(
                    round
                        .keys
                        .iter()
                        .zip(seen)
                        .filter(|(_, samples)| *samples == 0)
                        .map(|(key, _)| *key),
                );
            }
        }
        round.readable.unmap();
        round.is_ready.store(false, Ordering::Release);
        self.free.push(round);
    }

    pub fn hides(&mut self, key: Key, volume: Volume) -> bool {
        if self.asked.len() >= MOST_QUERIES || !self.can_judge(&volume) {
            return false;
        }
        self.asked.push((key, volume));
        self.hidden.contains(&key)
    }

    fn can_judge(&self, volume: &Volume) -> bool {
        let offset = volume.center - self.eye;
        let is_away = volume.half.iter().any(|side| {
            let length = side.length();
            offset.dot(*side).abs() > (length + self.margin_m + EYE_CLEARANCE_M) * length
        });
        is_away
            && self.normals.iter().all(|normal| {
                let radius: f64 = volume.half.iter().map(|side| side.dot(*normal).abs()).sum();
                normal.dot(offset) >= radius
            })
    }

    pub fn queries(&self) -> Option<&wgpu::QuerySet> {
        self.current.as_ref().map(|round| &round.queries)
    }

    pub fn ask(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass) {
        let Some(round) = &mut self.current else {
            return;
        };
        round.keys.clear();
        if self.asked.is_empty() {
            return;
        }
        let margin_m = self.margin_m;
        let boxes: Vec<BoxInstance> = self
            .asked
            .iter()
            .map(|(_, volume)| {
                let [east, north, up] = volume.half.map(|side| {
                    let length = side.length().max(0.01);
                    (side * ((length + margin_m) / length)).as_vec3()
                });
                BoxInstance {
                    center: (volume.center - self.eye).as_vec3(),
                    east,
                    north,
                    up,
                }
            })
            .collect();
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, gpu.vertex_buffer(&boxes).slice(..));
        for (index, (key, _)) in (0_u32..).zip(&self.asked) {
            pass.begin_occlusion_query(index);
            pass.draw(0..14, index..index + 1);
            pass.end_occlusion_query();
            round.keys.push(*key);
        }
    }

    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        if let Some(round) = self.current.as_ref().filter(|round| !round.keys.is_empty()) {
            let count = round.keys.len() as u32;
            encoder.resolve_query_set(&round.queries, 0..count, &self.resolved, 0);
            encoder.copy_buffer_to_buffer(&self.resolved, 0, &round.readable, 0, BYTES);
        }
    }

    pub fn finish(&mut self) {
        let Some(mut round) = self.current.take() else {
            return;
        };
        if round.keys.is_empty() {
            self.free.push(round);
            return;
        }
        round.number = self.number;
        let is_ready = round.is_ready.clone();
        round
            .readable
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |_| {
                is_ready.store(true, Ordering::Release);
            });
        self.waiting.push(round);
    }

    pub fn summary(&self) -> (usize, usize) {
        (self.hidden.len(), self.asked.len())
    }
}
