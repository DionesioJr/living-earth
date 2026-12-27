use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
pub mod casters;
mod urgency;
use earth_core::data_file::DataError;
use earth_core::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M};
use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;
use glam::DVec3;

use crate::renderer::Gpu;
use crate::stats;
use urgency::{by_urgency, is_in_view};

const LEVEL: u8 = 14;
const WORKERS: usize = 2;
pub const TILE_RADIUS_M: f64 = 1_800.0;
const KEPT_BEYOND: f64 = 1.25;
const CACHE_BYTES: u64 = 320 * 1024 * 1024;

pub trait TileSource: Send + Sync + 'static {
    type Block: Send;

    fn reaches_m(&self) -> &'static [f64];

    fn covers(&self, tile: TileId) -> bool;

    fn level(&self) -> u8 {
        LEVEL
    }

    fn radius_m(&self) -> f64 {
        TILE_RADIUS_M
    }

    fn bytes(block: &Self::Block) -> u64;

    fn load(
        &self,
        tile: TileId,
        detail: usize,
        gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<Self::Block>, DataError>;
}

type Job = (TileId, usize);

struct Finished<B> {
    job: Job,
    loaded: Result<Option<B>, DataError>,
}

#[derive(Default)]
struct State {
    queue: Vec<Job>,
    in_flight: HashSet<Job>,
    gpu: Option<Gpu>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

struct Version<B> {
    block: Option<B>,
    bytes: u64,
    last_used: u64,
    is_held: bool,
}

pub struct TileStream<S: TileSource> {
    source: Arc<S>,
    shared: Arc<Shared>,
    finished: Receiver<Finished<S::Block>>,
    versions: HashMap<Job, Version<S::Block>>,
    drawn: Vec<Job>,
    covered: HashMap<TileId, bool>,
    frame: u64,
    reductions: u32,
    loaded_count: usize,
    pending: usize,
    problem: Option<String>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<S: TileSource> TileStream<S> {
    pub fn start(source: S, terrain: Arc<TerrainStore>) -> Self {
        let (sender, finished) = channel();
        let source = Arc::new(source);
        let shared = Arc::new(Shared::default());
        for _ in 0..WORKERS {
            let (shared, sender) = (shared.clone(), sender.clone());
            let (source, terrain) = (source.clone(), terrain.clone());
            thread::spawn(move || work(&shared, &sender, &*source, &terrain));
        }
        Self {
            source,
            shared,
            finished,
            versions: HashMap::new(),
            drawn: Vec::new(),
            covered: HashMap::new(),
            frame: 0,
            reductions: 0,
            loaded_count: 0,
            pending: 0,
            problem: None,
        }
    }

    pub fn update(
        &mut self,
        gpu: &Gpu,
        eye: DVec3,
        frustum_normals: &[DVec3; 5],
        reach_scale: f64,
        reductions: u32,
        shows: bool,
    ) {
        self.frame += 1;
        while let Ok(finished) = self.finished.try_recv() {
            self.shared.lock().in_flight.remove(&finished.job);
            let block = finished.loaded.unwrap_or_else(|problem| {
                self.problem = Some(problem.to_string());
                None
            });
            self.loaded_count += 1;
            stats::tile_loaded();
            let version = Version {
                bytes: block.as_ref().map_or(0, S::bytes),
                block,
                last_used: self.frame,
                is_held: false,
            };
            self.versions.insert(finished.job, version);
        }
        if reductions != self.reductions {
            self.reductions = reductions;
            release(&mut self.versions);
        }
        let reaches: Vec<f64> = self
            .source
            .reaches_m()
            .iter()
            .map(|reach| reach * reach_scale)
            .collect();
        let nearby = if shows {
            let source = &self.source;
            nearby_tiles(source.level(), eye, &reaches, |tile| {
                *self
                    .covered
                    .entry(tile)
                    .or_insert_with(|| source.covers(tile))
            })
        } else {
            Vec::new()
        };
        let Plan { jobs, chosen } = plan(&nearby, &reaches, &mut self.versions, CACHE_BYTES);
        self.drawn.clear();
        for (tile, detail) in chosen {
            let Some(version) = self.versions.get_mut(&(tile, detail)) else {
                continue;
            };
            version.last_used = self.frame;
            let radius = self.source.radius_m();
            if is_in_view(tile_center(tile) - eye, frustum_normals, radius)
                && version.block.is_some()
            {
                self.drawn.push((tile, detail));
            }
        }
        let (jobs, needed) = by_urgency(jobs, eye, frustum_normals, self.source.radius_m());
        self.pending = needed;
        self.request(gpu, jobs);
        self.forget_oldest();
    }

    fn forget_oldest(&mut self) {
        let mut excess = self
            .versions
            .values()
            .map(|version| version.bytes)
            .sum::<u64>()
            .saturating_sub(CACHE_BYTES);
        if excess == 0 {
            return;
        }
        let mut unused: Vec<(u64, Job, u64)> = self
            .versions
            .iter()
            .filter(|(_, version)| version.last_used < self.frame && version.bytes > 0)
            .map(|(job, version)| (version.last_used, *job, version.bytes))
            .collect();
        unused.sort_unstable_by_key(|(last_used, _, _)| *last_used);
        for (_, job, bytes) in unused {
            if excess == 0 {
                return;
            }
            self.versions.remove(&job);
            excess = excess.saturating_sub(bytes);
        }
    }

    fn request(&self, gpu: &Gpu, jobs: Vec<Job>) {
        let mut state = self.shared.lock();
        state.queue = jobs
            .into_iter()
            .rev()
            .filter(|job| !state.in_flight.contains(job))
            .collect();
        if state.queue.is_empty() {
            return;
        }
        state.gpu.get_or_insert_with(|| gpu.clone());
        drop(state);
        self.shared.wake.notify_all();
    }

    pub fn drawn(&self) -> impl Iterator<Item = &S::Block> {
        self.drawn
            .iter()
            .filter_map(|job| self.versions.get(job)?.block.as_ref())
    }

    pub fn pending(&self) -> usize {
        self.pending
    }

    pub fn loaded_count(&self) -> usize {
        self.loaded_count
    }

    pub fn problem(&self) -> Option<&String> {
        self.problem.as_ref()
    }

    pub fn source(&self) -> &S {
        &self.source
    }
}

struct Plan {
    jobs: Vec<Job>,
    chosen: Vec<Job>,
}

fn plan<B>(
    nearby: &[(TileId, f64)],
    reaches: &[f64],
    versions: &mut HashMap<Job, Version<B>>,
    budget_bytes: u64,
) -> Plan {
    let bytes = |versions: &HashMap<Job, Version<B>>, tile, detail| {
        versions
            .get(&(tile, detail))
            .map_or(0, |version| version.bytes)
    };
    let usual: Vec<Option<usize>> = nearby
        .iter()
        .map(|&(tile, distance)| {
            best_version(detail_at(reaches, distance), reaches.len(), |detail| {
                versions.contains_key(&(tile, detail))
            })
        })
        .collect();
    let usual_bytes: u64 = nearby
        .iter()
        .zip(&usual)
        .filter_map(|(&(tile, _), detail)| Some(bytes(versions, tile, (*detail)?)))
        .sum();
    let mut spare_bytes = budget_bytes.saturating_sub(usual_bytes);
    let mut jobs = Vec::new();
    let mut chosen = Vec::new();
    for (&(tile, distance), usual) in nearby.iter().zip(usual) {
        let Some(mut detail) = usual else {
            jobs.extend(detail_at(reaches, distance).map(|wanted| (tile, wanted)));
            continue;
        };
        let held = (0..detail).find(|finer| {
            versions
                .get(&(tile, *finer))
                .is_some_and(|version| version.is_held)
        });
        let mut holds_finer = false;
        if let Some(held) = held {
            let extra = bytes(versions, tile, held).saturating_sub(bytes(versions, tile, detail));
            if extra <= spare_bytes {
                spare_bytes -= extra;
                detail = held;
                holds_finer = true;
            }
        }
        let is_loaded = |detail: usize| versions.contains_key(&(tile, detail));
        let wanted = detail_at(reaches, distance);
        if let Some(wanted) = wanted
            && !holds_finer
            && !is_loaded(wanted)
            && !(0..wanted)
                .any(|finer| is_loaded(finer) && distance <= reaches[finer] * KEPT_BEYOND)
        {
            jobs.push((tile, wanted));
        }
        if let Some(version) = versions.get_mut(&(tile, detail)) {
            version.is_held = true;
        }
        chosen.push((tile, detail));
    }
    Plan { jobs, chosen }
}

fn release<B>(versions: &mut HashMap<Job, Version<B>>) {
    for version in versions.values_mut() {
        version.is_held = false;
    }
}

fn detail_at(reaches_m: &[f64], distance_m: f64) -> Option<usize> {
    reaches_m.iter().position(|reach| distance_m <= *reach)
}

fn best_version(
    wanted: Option<usize>,
    details: usize,
    is_loaded: impl Fn(usize) -> bool,
) -> Option<usize> {
    let wanted = wanted.unwrap_or(details - 1);
    (0..=wanted)
        .rev()
        .chain(wanted + 1..details)
        .find(|detail| is_loaded(*detail))
}

fn tile_center(tile: TileId) -> DVec3 {
    let bounds = tile.bounds();
    Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).to_ecef()
}

fn nearby_tiles(
    level: u8,
    eye: DVec3,
    reaches_m: &[f64],
    mut covers: impl FnMut(TileId) -> bool,
) -> Vec<(TileId, f64)> {
    let farthest = reaches_m.iter().copied().fold(0.0, f64::max) * KEPT_BEYOND;
    let below = Geodetic::from_ecef(eye);
    if below.height_m > farthest {
        return Vec::new();
    }
    let middle = TileId::containing(level, below.latitude_deg, below.longitude_deg);
    let bounds = middle.bounds();
    let tile_height = bounds.size.to_radians() * SEMI_MAJOR_AXIS_M;
    let tile_width = tile_height * bounds.widest_parallel().max(0.1);
    let reach = |size: f64| (farthest / size).ceil() as i32;
    let (columns, rows) = (reach(tile_width), reach(tile_height));
    let mut nearby: Vec<(TileId, f64)> = (-rows..=rows)
        .flat_map(|south| (-columns..=columns).map(move |east| (east, south)))
        .filter_map(|(east, south)| middle.neighbor(east, south))
        .filter(|tile| covers(*tile))
        .map(|tile| (tile, tile_center(tile).distance(eye)))
        .filter(|(_, distance)| *distance <= farthest)
        .collect();
    nearby.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    nearby.dedup_by_key(|(tile, _)| *tile);
    nearby
}

fn work<S: TileSource>(
    shared: &Shared,
    sender: &Sender<Finished<S::Block>>,
    source: &S,
    terrain: &TerrainStore,
) {
    loop {
        let (job, gpu) = {
            let mut state = shared.lock();
            loop {
                if let Some(gpu) = state.gpu.clone()
                    && let Some(job) = state.queue.pop()
                {
                    state.in_flight.insert(job);
                    break (job, gpu);
                }
                state = shared
                    .wake
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let ground = ground_tile(terrain, job.0);
        let heights = terrain.load(ground).heightfield;
        let loaded = source.load(job.0, job.1, &gpu, &|latitude, longitude| {
            let road = terrain
                .roads()
                .and_then(|roads| roads.ground_under(latitude, longitude));
            road.unwrap_or_else(|| {
                let (column, row) = ground.bounds().fractions(latitude, longitude);
                heights.sample(column, row)
            })
        });
        if sender.send(Finished { job, loaded }).is_err() {
            return;
        }
    }
}

fn ground_tile(terrain: &TerrainStore, tile: TileId) -> TileId {
    let bounds = tile.bounds();
    let (latitude, longitude) = (bounds.latitude(0.5), bounds.longitude(0.5));
    let finest = terrain
        .catalog()
        .finest_level(latitude, longitude)
        .unwrap_or(0);
    TileId::containing(finest.min(LEVEL).min(tile.level), latitude, longitude)
}

#[cfg(test)]
mod tests;
