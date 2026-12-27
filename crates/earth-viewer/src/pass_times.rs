use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Instant;

use crate::format::number;
use crate::renderer::Gpu;

const MOST_MARKS: u32 = 64;
const BYTES: u64 = MOST_MARKS as u64 * 8;

pub const FEATURES: wgpu::Features = wgpu::Features::TIMESTAMP_QUERY
    .union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
    .union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES);

pub struct PassTimes {
    queries: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    readable: wgpu::Buffer,
    period_ns: f64,
    names: Vec<&'static str>,
    pending: bool,
    totals: BTreeMap<(usize, &'static str), Vec<f64>>,
}

#[derive(Default)]
struct Laps {
    last: Option<Instant>,
    spent: BTreeMap<&'static str, f64>,
    frames: u32,
}

thread_local! {
    static LAPS: RefCell<Laps> = RefCell::default();
}

pub fn begin_frame() {
    if is_wanted() {
        LAPS.with_borrow_mut(|laps| {
            laps.last = Some(Instant::now());
            laps.frames += 1;
        });
    }
}

pub fn lap(name: &'static str) {
    LAPS.with_borrow_mut(|laps| {
        if let Some(last) = laps.last {
            *laps.spent.entry(name).or_default() += last.elapsed().as_secs_f64() * 1000.0;
            laps.last = Some(Instant::now());
        }
    });
}

pub fn is_wanted() -> bool {
    std::env::var_os("EARTH_STATS").is_some()
}

impl PassTimes {
    pub fn new(gpu: &Gpu) -> Option<Self> {
        if !is_wanted() || !gpu.device.features().contains(FEATURES) {
            return None;
        }
        let buffer = |usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pass times"),
                size: BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(Self {
            queries: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("pass times"),
                ty: wgpu::QueryType::Timestamp,
                count: MOST_MARKS,
            }),
            resolved: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            readable: buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
            period_ns: f64::from(gpu.queue.get_timestamp_period()),
            names: Vec::new(),
            pending: false,
            totals: BTreeMap::new(),
        })
    }

    pub fn after(&mut self, encoder: &mut wgpu::CommandEncoder, name: &'static str) {
        if let Some(index) = self.next(name) {
            encoder.write_timestamp(&self.queries, index);
        }
    }

    pub fn after_draws(&mut self, pass: &mut wgpu::RenderPass, name: &'static str) {
        if let Some(index) = self.next(name) {
            pass.write_timestamp(&self.queries, index);
        }
    }

    fn next(&mut self, name: &'static str) -> Option<u32> {
        lap(name);
        let index = self.names.len() as u32;
        (index < MOST_MARKS).then(|| {
            self.names.push(name);
            index
        })
    }

    pub fn finish(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let count = self.names.len() as u32;
        encoder.resolve_query_set(&self.queries, 0..count, &self.resolved, 0);
        encoder.copy_buffer_to_buffer(&self.resolved, 0, &self.readable, 0, BYTES);
        self.pending = true;
    }

    pub fn collect(&mut self, gpu: &Gpu) {
        if !std::mem::take(&mut self.pending) {
            return;
        }
        self.readable
            .slice(..)
            .map_async(wgpu::MapMode::Read, |_| {});
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        if let Ok(bytes) = self.readable.slice(..).get_mapped_range() {
            let times: Vec<u64> = bytemuck::pod_collect_to_vec(&bytes);
            for index in 1..self.names.len() {
                let spent = times[index].saturating_sub(times[index - 1]) as f64;
                self.totals
                    .entry((index, self.names[index]))
                    .or_default()
                    .push(spent * self.period_ns / 1e6);
            }
        }
        self.readable.unmap();
        self.names.clear();
    }

    pub fn discard(&mut self) {
        LAPS.take();
        self.pending = false;
        self.names.clear();
    }

    pub fn report(&mut self) {
        for ((_, name), mut times) in std::mem::take(&mut self.totals) {
            times.sort_by(f64::total_cmp);
            println!("      {name}: {} ms", number(times[times.len() / 2], 2));
        }
        let laps = LAPS.take();
        let mut spent: Vec<(&str, f64)> = laps.spent.into_iter().collect();
        spent.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (name, total) in spent {
            let each = total / f64::from(laps.frames.max(1));
            println!("      processador, {name}: {} ms", number(each, 2));
        }
    }
}
