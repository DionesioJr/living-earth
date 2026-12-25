use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
pub mod casters;
use earth_core::data_file::DataError;
use earth_core::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M};
use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;
use glam::DVec3;

use crate::renderer::Gpu;

const LEVEL: u8 = 14;
const WORKERS: usize = 2;
pub const TILE_RADIUS_M: f64 = 1_100.0;
const KEPT_BEYOND: f64 = 1.25;
const CACHE_BYTES: u64 = 320 * 1024 * 1024;

pub trait TileSource: Send + Sync + 'static {
    type Block: Send;

    fn reaches_m(&self) -> &'static [f64];

    fn covers(&self, tile: TileId) -> bool;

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
            nearby_tiles(eye, &reaches, |tile| self.source.covers(tile))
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
            let offset = tile_center(tile) - eye;
            let is_in_view = frustum_normals
                .iter()
                .all(|normal| normal.dot(offset) > -TILE_RADIUS_M);
            if is_in_view && version.block.is_some() {
                self.drawn.push((tile, detail));
            }
        }
        self.pending = jobs.len();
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
    eye: DVec3,
    reaches_m: &[f64],
    covers: impl Fn(TileId) -> bool,
) -> Vec<(TileId, f64)> {
    let farthest = reaches_m.iter().copied().fold(0.0, f64::max) * KEPT_BEYOND;
    let below = Geodetic::from_ecef(eye);
    if below.height_m > farthest {
        return Vec::new();
    }
    let middle = TileId::containing(LEVEL, below.latitude_deg, below.longitude_deg);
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
    nearby.sort_by(|a, b| a.1.total_cmp(&b.1));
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
            let (column, row) = ground.bounds().fractions(latitude, longitude);
            heights.sample(column, row)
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
    TileId::containing(finest.min(LEVEL), latitude, longitude)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REACHES_M: [f64; 2] = [2_000.0, 20_000.0];

    #[test]
    fn nearest_tiles_come_first_with_full_detail() {
        let eye = Geodetic::new(-8.12, -34.899, 300.0).to_ecef();
        let nearby = nearby_tiles(eye, &REACHES_M, |_| true);
        assert_eq!(nearby[0].0, TileId::containing(LEVEL, -8.12, -34.899));
        assert_eq!(detail_at(&REACHES_M, nearby[0].1), Some(0));
        assert!(nearby.is_sorted_by(|a, b| a.1 <= b.1));
        assert!(nearby.last().unwrap().1 > REACHES_M[1]);
    }

    #[test]
    fn uses_the_closest_version_already_loaded() {
        let choose =
            |wanted, loaded: &[usize]| best_version(wanted, 4, |detail| loaded.contains(&detail));
        assert_eq!(choose(Some(1), &[0, 1, 2]), Some(1));
        assert_eq!(choose(Some(2), &[0, 1, 3]), Some(1));
        assert_eq!(choose(Some(0), &[2, 3]), Some(2));
        assert_eq!(choose(None, &[0, 3]), Some(3));
        assert_eq!(choose(Some(1), &[]), None);
    }

    type Loaded = HashMap<Job, Version<()>>;

    fn a_tile() -> TileId {
        TileId::containing(LEVEL, -8.12, -34.899)
    }

    fn version(bytes: u64) -> Version<()> {
        Version {
            block: Some(()),
            bytes,
            last_used: 0,
            is_held: false,
        }
    }

    fn frame(versions: &mut Loaded, nearby: &[(TileId, f64)], scale: f64) -> Plan {
        let reaches = REACHES_M.map(|reach| reach * scale);
        plan(nearby, &reaches, versions, 1_000)
    }

    #[test]
    fn detail_never_gets_worse_while_the_eye_goes_back_and_forth() {
        let mut versions = Loaded::new();
        let mut waiting = None;
        let mut finest = usize::MAX;
        let distances = [3_000.0, 3_000.0, 1_900.0, 1_900.0, 1_900.0, 2_100.0];
        let climbing = [9_000.0, 2_100.0, 1_900.0, 3_000.0, 1_500.0, 15_000.0];
        for distance in distances.into_iter().chain(climbing) {
            if let Some(job) = waiting {
                versions.insert(job, version(1));
            }
            let planned = frame(&mut versions, &[(a_tile(), distance)], 1.0);
            waiting = planned.jobs.first().copied();
            if let Some(&(_, detail)) = planned.chosen.first() {
                assert!(detail <= finest, "{distance}: {detail} after {finest}");
                finest = detail;
            }
        }
        assert_eq!(finest, 0);
    }

    #[test]
    fn a_quality_reduction_releases_the_held_detail() {
        let mut versions = Loaded::new();
        versions.insert((a_tile(), 0), version(1));
        versions.insert((a_tile(), 1), version(1));
        let nearby = [(a_tile(), 1_900.0)];
        assert_eq!(frame(&mut versions, &nearby, 1.0).chosen, [(a_tile(), 0)]);
        assert_eq!(frame(&mut versions, &nearby, 0.7).chosen, [(a_tile(), 0)]);
        release(&mut versions);
        assert_eq!(frame(&mut versions, &nearby, 0.7).chosen, [(a_tile(), 1)]);
        assert_eq!(frame(&mut versions, &nearby, 0.7).chosen, [(a_tile(), 1)]);
    }

    #[test]
    fn held_detail_never_exceeds_the_cache() {
        let other = a_tile().neighbor(1, 0).unwrap();
        let mut versions = Loaded::new();
        for tile in [a_tile(), other] {
            versions.insert((tile, 0), version(600));
            versions.insert((tile, 1), version(100));
        }
        frame(&mut versions, &[(a_tile(), 1_000.0)], 1.0);
        frame(&mut versions, &[(other, 1_000.0)], 1.0);
        let planned = frame(&mut versions, &[(a_tile(), 5_000.0), (other, 6_000.0)], 1.0);
        assert_eq!(planned.chosen, [(a_tile(), 0), (other, 1)]);
    }

    #[test]
    fn nothing_is_wanted_from_space() {
        let eye = Geodetic::new(-8.12, -34.899, 100_000.0).to_ecef();
        assert!(nearby_tiles(eye, &REACHES_M, |_| true).is_empty());
        assert_eq!(detail_at(&REACHES_M, 100_000.0), None);
    }
}
