use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use earth_core::buildings::{Probe, ReliefLimits, ReliefMesh, StyleBook, WallSet};
use earth_core::cells::{FacingCell, group_facing};
use glam::{DVec3, Vec3};

use super::buildings::BuildingBlock;
use crate::renderer::Gpu;
use crate::tile_stream::casters::Casters;

pub const MARGIN_M: f64 = 30.0;
const SHORTEST_REACH_M: f64 = 8.0;
const RELIEF_CELL_M: f32 = 25.0;
const ROOF_CELL_M: f32 = 75.0;

pub struct Geometry {
    pub vertices: wgpu::Buffer,
    pub solid: Option<(wgpu::Buffer, Vec<FacingCell>)>,
    pub cut: Option<(wgpu::Buffer, Vec<FacingCell>)>,
    pub casting: Option<(wgpu::Buffer, Vec<FacingCell>)>,
    reach_m: f64,
}

pub struct NearMesh {
    pub relief: Option<Geometry>,
    pub roofs: Option<Geometry>,
    pub probe: Probe,
    pub origin: DVec3,
    pub axes: [Vec3; 3],
    pub blocks: BTreeSet<u64>,
    pub generation: u64,
}

#[derive(Clone, Copy)]
pub struct NearView<'a> {
    pub mesh: &'a NearMesh,
    pub reach_m: f32,
    pub roof_reach_m: f32,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct NearLimits {
    pub relief: Option<(f64, usize)>,
    pub roofs: Option<(f64, usize)>,
}

impl NearLimits {
    pub fn new(relief: Option<ReliefLimits>, roofs: Option<ReliefLimits>) -> Self {
        let pair = |limits: ReliefLimits| (limits.reach_m, limits.triangles);
        Self {
            relief: relief.map(pair),
            roofs: roofs.map(pair),
        }
    }

    fn any(self) -> bool {
        self.relief.is_some() || self.roofs.is_some()
    }
}

struct Job {
    gpu: Gpu,
    sets: Vec<Arc<WallSet>>,
    blocks: BTreeSet<u64>,
    eye: DVec3,
    limits: NearLimits,
    generation: u64,
}

pub struct NearFacades {
    jobs: Sender<Job>,
    built: Receiver<(NearMesh, NearLimits)>,
    current: Option<(NearMesh, NearLimits)>,
    limits: NearLimits,
    is_busy: bool,
    is_stale: bool,
    generation: u64,
}

fn axes_at(origin: DVec3) -> [Vec3; 3] {
    let up = origin.normalize_or(DVec3::Z).as_vec3();
    let east = Vec3::Z.cross(up).normalize_or(Vec3::X);
    [east, up.cross(east), up]
}

fn upload(gpu: &Gpu, mesh: &ReliefMesh, cell_m: f32) -> Option<Geometry> {
    let axes = axes_at(mesh.origin);
    let indices = |list: &[u32]| {
        (!list.is_empty()).then(|| {
            let mut list = list.to_vec();
            let cells = group_facing(&mut list, cell_m, |index| {
                let position = Vec3::from(mesh.vertices[index as usize].position);
                Vec3::from(axes.map(|axis| axis.dot(position)))
            });
            (gpu.index_buffer(&list), cells)
        })
    };
    let (solid, cut): (Vec<[u32; 3]>, Vec<[u32; 3]>) = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .partition(|triangle| mesh.vertices[triangle[0] as usize].is_solid());
    (!mesh.vertices.is_empty()).then(|| Geometry {
        vertices: gpu.vertex_buffer(&mesh.vertices),
        solid: indices(solid.as_flattened()),
        cut: indices(cut.as_flattened()),
        casting: indices(&mesh.casting_indices),
        reach_m: mesh.reach_m,
    })
}

fn build(job: Job, styles: &StyleBook) -> (NearMesh, NearLimits) {
    let widened = |(reach_m, triangles): (f64, usize)| ReliefLimits {
        reach_m: reach_m + MARGIN_M,
        triangles,
    };
    let relief = job.limits.relief.map(widened).and_then(|limits| {
        upload(
            &job.gpu,
            &ReliefMesh::build(&job.sets, styles, job.eye, limits),
            RELIEF_CELL_M,
        )
    });
    let roofs = job.limits.roofs.map(widened).and_then(|limits| {
        let mesh = ReliefMesh::rooftops(&job.sets, job.eye, limits);
        upload(&job.gpu, &mesh, ROOF_CELL_M)
    });
    let near = NearMesh {
        relief,
        roofs,
        probe: Probe::around(&job.sets, job.eye),
        origin: job.eye,
        axes: axes_at(job.eye),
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
            limits: NearLimits::default(),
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
        limits: NearLimits,
    ) {
        if let Ok(built) = self.built.try_recv() {
            self.current = Some(built);
            self.is_busy = false;
        }
        self.limits = limits;
        if !limits.any() {
            self.current = None;
            self.is_stale = false;
            return;
        }
        let found: Vec<(u64, Arc<WallSet>)> = nearby
            .blocks
            .iter()
            .filter_map(|(_, block)| Some((block.id, block.walls.clone()?)))
            .collect();
        let blocks: BTreeSet<u64> = found.iter().map(|(id, _)| *id).collect();
        self.is_stale = self.current.as_ref().is_none_or(|(mesh, built_with)| {
            mesh.blocks != blocks
                || *built_with != limits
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
        usize::from(self.limits.any() && (self.is_busy || self.is_stale))
    }

    pub fn view(&self, eye: DVec3) -> Option<NearView<'_>> {
        let (mesh, _) = self.current.as_ref()?;
        let moved = eye.distance(mesh.origin);
        let reach = |geometry: &Option<Geometry>, limit: Option<(f64, usize)>| {
            let reach = geometry
                .as_ref()
                .zip(limit)
                .map_or(0.0, |(geometry, (most, _))| {
                    (geometry.reach_m - moved).min(most)
                });
            if reach >= SHORTEST_REACH_M {
                reach as f32
            } else {
                0.0
            }
        };
        self.limits.any().then(|| NearView {
            mesh,
            reach_m: reach(&mesh.relief, self.limits.relief),
            roof_reach_m: reach(&mesh.roofs, self.limits.roofs),
        })
    }
}
