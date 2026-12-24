use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use earth_core::buildings::{BuildingMesh, BuildingStore};
use earth_core::data_file::DataError;
use earth_core::geodesy::Geodetic;
use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;
use glam::DVec3;

use crate::layers::buildings::BuildingBlock;
use crate::renderer::Gpu;

const LEVEL: u8 = 14;
const WORKERS: usize = 2;
const TILE_RADIUS_M: f64 = 1_100.0;
const KEPT_BEYOND: f64 = 1.25;
const DETAILS: [Detail; 4] = [
    Detail {
        until_m: 2_000.0,
        smallest_size_m: 0.0,
    },
    Detail {
        until_m: 4_000.0,
        smallest_size_m: 8.0,
    },
    Detail {
        until_m: 8_000.0,
        smallest_size_m: 15.0,
    },
    Detail {
        until_m: 20_000.0,
        smallest_size_m: 28.0,
    },
];

struct Detail {
    until_m: f64,
    smallest_size_m: f64,
}

type Job = (TileId, usize);

struct Finished {
    job: Job,
    block: Option<BuildingBlock>,
    problem: Option<DataError>,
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

struct LoadedTile {
    detail: usize,
    block: Option<BuildingBlock>,
}

pub struct Buildings {
    store: Arc<BuildingStore>,
    shared: Arc<Shared>,
    finished: Receiver<Finished>,
    tiles: HashMap<TileId, LoadedTile>,
    drawn: Vec<TileId>,
    pending: usize,
    pub problem: Option<String>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Buildings {
    pub fn start(store: BuildingStore, terrain: TerrainStore) -> Self {
        let (sender, finished) = channel();
        let (store, terrain) = (Arc::new(store), Arc::new(terrain));
        let shared = Arc::new(Shared::default());
        for _ in 0..WORKERS {
            let (shared, sender) = (shared.clone(), sender.clone());
            let (store, terrain) = (store.clone(), terrain.clone());
            thread::spawn(move || work(&shared, &sender, &store, &terrain));
        }
        Self {
            store,
            shared,
            finished,
            tiles: HashMap::new(),
            drawn: Vec::new(),
            pending: 0,
            problem: None,
        }
    }

    pub fn update(&mut self, gpu: &Gpu, eye: DVec3, frustum_normals: &[DVec3; 5], shows: bool) {
        while let Ok(finished) = self.finished.try_recv() {
            self.shared.lock().in_flight.remove(&finished.job);
            if let Some(problem) = finished.problem {
                self.problem = Some(problem.to_string());
            }
            let (tile, detail) = finished.job;
            let block = finished.block;
            self.tiles.insert(tile, LoadedTile { detail, block });
        }
        let nearby = if shows {
            nearby_tiles(eye, |tile| self.store.covers(tile))
        } else {
            Vec::new()
        };
        let jobs: Vec<Job> = nearby
            .iter()
            .filter_map(|(tile, distance)| {
                let wanted = detail_at(*distance)?;
                let is_ready = self.tiles.get(tile).is_some_and(|loaded| {
                    loaded.detail == wanted
                        || (loaded.detail < wanted
                            && *distance <= DETAILS[loaded.detail].until_m * KEPT_BEYOND)
                });
                (!is_ready).then_some((*tile, wanted))
            })
            .collect();
        self.pending = jobs.len();
        self.request(gpu, jobs);
        let kept: HashSet<TileId> = nearby.iter().map(|(tile, _)| *tile).collect();
        self.tiles.retain(|tile, _| kept.contains(tile));
        self.drawn = nearby
            .iter()
            .map(|(tile, _)| *tile)
            .filter(|tile| {
                let offset = tile_center(*tile) - eye;
                self.tiles.get(tile).is_some_and(|it| it.block.is_some())
                    && frustum_normals
                        .iter()
                        .all(|normal| normal.dot(offset) > -TILE_RADIUS_M)
            })
            .collect();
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

    pub fn drawn(&self) -> impl Iterator<Item = &BuildingBlock> {
        self.drawn
            .iter()
            .filter_map(|tile| self.tiles.get(tile)?.block.as_ref())
    }

    pub fn pending(&self) -> usize {
        self.pending
    }

    pub fn attributions(&self, latitude: f64, longitude: f64) -> impl Iterator<Item = &str> {
        self.store
            .metadata()
            .filter(move |metadata| metadata.contains(latitude, longitude))
            .map(|metadata| metadata.attribution.as_str())
    }
}

fn detail_at(distance_m: f64) -> Option<usize> {
    DETAILS
        .iter()
        .position(|detail| distance_m <= detail.until_m)
}

fn tile_center(tile: TileId) -> DVec3 {
    let bounds = tile.bounds();
    Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).to_ecef()
}

fn nearby_tiles(eye: DVec3, covers: impl Fn(TileId) -> bool) -> Vec<(TileId, f64)> {
    let farthest = DETAILS[DETAILS.len() - 1].until_m * KEPT_BEYOND;
    let below = Geodetic::from_ecef(eye);
    if below.height_m > farthest {
        return Vec::new();
    }
    let middle = TileId::containing(LEVEL, below.latitude_deg, below.longitude_deg);
    let bounds = middle.bounds();
    let tile_height = bounds.size.to_radians() * earth_core::geodesy::SEMI_MAJOR_AXIS_M;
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

fn work(shared: &Shared, sender: &Sender<Finished>, store: &BuildingStore, terrain: &TerrainStore) {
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
        let finished = match store.load(job.0) {
            Ok(content) => {
                let ground = ground_tile(terrain, job.0);
                let heights = terrain.load(ground).heightfield;
                let mesh = BuildingMesh::build(
                    job.0,
                    &content.buildings,
                    DETAILS[job.1].smallest_size_m,
                    |latitude, longitude| {
                        let (column, row) = ground.bounds().fractions(latitude, longitude);
                        heights.sample(column, row)
                    },
                );
                Finished {
                    job,
                    block: BuildingBlock::upload(&gpu, &mesh),
                    problem: None,
                }
            }
            Err(problem) => Finished {
                job,
                block: None,
                problem: Some(problem),
            },
        };
        if sender.send(finished).is_err() {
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

    #[test]
    fn nearest_tiles_come_first_with_full_detail() {
        let eye = Geodetic::new(-8.12, -34.899, 300.0).to_ecef();
        let nearby = nearby_tiles(eye, |_| true);
        assert_eq!(nearby[0].0, TileId::containing(LEVEL, -8.12, -34.899));
        assert_eq!(detail_at(nearby[0].1), Some(0));
        assert!(nearby.is_sorted_by(|a, b| a.1 <= b.1));
        assert!(nearby.last().unwrap().1 > DETAILS[DETAILS.len() - 1].until_m);
    }

    #[test]
    fn nothing_is_wanted_from_space() {
        let eye = Geodetic::new(-8.12, -34.899, 100_000.0).to_ecef();
        assert!(nearby_tiles(eye, |_| true).is_empty());
        assert_eq!(detail_at(100_000.0), None);
    }
}
