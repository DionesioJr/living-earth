use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use earth_core::buildings::{ReliefLimits, ReliefMesh, StyleBook, WallSet};
use glam::DVec3;

use super::buildings::BuildingBlock;
use crate::renderer::Gpu;
use crate::tile_stream::casters::Casters;

pub const MARGIN_M: f64 = 30.0;
const SHORTEST_REACH_M: f64 = 8.0;

pub struct NearMesh {
    pub vertices: Option<wgpu::Buffer>,
    pub indices: Option<(wgpu::Buffer, u32)>,
    pub casting: Option<(wgpu::Buffer, u32)>,
    pub origin: DVec3,
    reach_m: f64,
    pub blocks: BTreeSet<u64>,
    pub generation: u64,
}

#[derive(Clone, Copy)]
pub struct NearView<'a> {
    pub mesh: &'a NearMesh,
    pub reach_m: f32,
}

struct Job {
    gpu: Gpu,
    sets: Vec<Arc<WallSet>>,
    blocks: BTreeSet<u64>,
    eye: DVec3,
    limits: ReliefLimits,
    generation: u64,
}

pub struct NearFacades {
    jobs: Sender<Job>,
    built: Receiver<(NearMesh, ReliefLimits)>,
    current: Option<(NearMesh, ReliefLimits)>,
    limits: Option<ReliefLimits>,
    is_busy: bool,
    is_stale: bool,
    generation: u64,
}

fn same(a: ReliefLimits, b: ReliefLimits) -> bool {
    a.reach_m == b.reach_m && a.triangles == b.triangles
}

fn build(job: Job, styles: &StyleBook) -> (NearMesh, ReliefLimits) {
    let limits = ReliefLimits {
        reach_m: job.limits.reach_m + MARGIN_M,
        ..job.limits
    };
    let mesh = ReliefMesh::build(&job.sets, styles, job.eye, limits);
    let indices =
        |list: &[u32]| (!list.is_empty()).then(|| (job.gpu.index_buffer(list), list.len() as u32));
    let near = NearMesh {
        vertices: (!mesh.vertices.is_empty()).then(|| job.gpu.vertex_buffer(&mesh.vertices)),
        indices: indices(&mesh.indices),
        casting: indices(&mesh.casting_indices),
        origin: mesh.origin,
        reach_m: mesh.reach_m,
        blocks: job.blocks,
        generation: job.generation,
    };
    (near, job.limits)
}

impl NearFacades {
    pub fn start(styles: StyleBook) -> Self {
        let (jobs, waiting) = channel::<Job>();
        let (sender, built) = channel();
        thread::spawn(move || {
            while let Ok(job) = waiting.recv() {
                if sender.send(build(job, &styles)).is_err() {
                    return;
                }
            }
        });
        Self {
            jobs,
            built,
            current: None,
            limits: None,
            is_busy: false,
            is_stale: false,
            generation: 0,
        }
    }

    pub fn update(
        &mut self,
        gpu: &Gpu,
        eye: DVec3,
        nearby: Casters<'_, BuildingBlock>,
        limits: Option<ReliefLimits>,
    ) {
        if let Ok(built) = self.built.try_recv() {
            self.current = Some(built);
            self.is_busy = false;
        }
        self.limits = limits;
        let Some(limits) = limits else {
            self.current = None;
            self.is_stale = false;
            return;
        };
        let found: Vec<(u64, Arc<WallSet>)> = nearby
            .blocks
            .iter()
            .filter_map(|(_, block)| Some((block.id, block.walls.clone()?)))
            .collect();
        let blocks: BTreeSet<u64> = found.iter().map(|(id, _)| *id).collect();
        self.is_stale = self.current.as_ref().is_none_or(|(mesh, built_with)| {
            mesh.blocks != blocks
                || !same(*built_with, limits)
                || eye.distance(mesh.origin) > MARGIN_M / 2.0
        });
        if !self.is_stale || self.is_busy {
            return;
        }
        self.generation += 1;
        let job = Job {
            gpu: gpu.clone(),
            sets: found.into_iter().map(|(_, walls)| walls).collect(),
            blocks,
            eye,
            limits,
            generation: self.generation,
        };
        self.is_busy = self.jobs.send(job).is_ok();
    }

    pub fn pending(&self) -> usize {
        usize::from(self.limits.is_some() && (self.is_busy || self.is_stale))
    }

    pub fn view(&self, eye: DVec3) -> Option<NearView<'_>> {
        let limits = self.limits?;
        let (mesh, _) = self.current.as_ref()?;
        let reach = (mesh.reach_m - eye.distance(mesh.origin)).min(limits.reach_m);
        (reach >= SHORTEST_REACH_M).then_some(NearView {
            mesh,
            reach_m: reach as f32,
        })
    }
}
