use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

use earth_core::data_file::DataError;
use earth_core::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M};
use earth_core::ground_color::GroundColorStore;
use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;
use earth_core::water_layer::WaterAtlas;
use glam::DVec3;

use super::area::Sources;
use super::carpet::{CARPET_LEVELS_BELOW, CarpetTile};
use super::scatter::{CHUNK_LEVELS_BELOW, Chunk};
use super::species::{CARPET_END_M, FARTHEST_PLANT_M};

const AREA_LEVEL: u8 = 14;
const WORKERS: usize = 3;
const SEEN_BELOW_M: f64 = 400.0;
const KEPT_BEYOND: f64 = 1.2;

pub struct MeadowFolders {
    pub regions: PathBuf,
    pub details: PathBuf,
}

pub struct PlantChunk {
    pub anchor: TileId,
    pub chunk: Chunk,
}

pub(super) enum Built {
    Chunk(Option<Arc<PlantChunk>>),
    Carpet(Option<Arc<CarpetTile>>),
}

#[derive(Default)]
struct Queue {
    jobs: Mutex<Vec<TileId>>,
    wake: Condvar,
}

type Answer = (TileId, Result<Built, String>);

pub struct Meadow {
    queue: Arc<Queue>,
    answers: Receiver<Answer>,
    chunks: HashMap<TileId, Option<Arc<PlantChunk>>>,
    carpets: HashMap<TileId, Option<Arc<CarpetTile>>>,
    waiting: HashSet<TileId>,
    wanted: Vec<TileId>,
    shown: Vec<Arc<PlantChunk>>,
    shown_carpets: Vec<Arc<CarpetTile>>,
    center: Option<(TileId, u32)>,
    version: u64,
    pub problem: Option<String>,
}

fn work(queue: &Queue, sources: &Sources, sender: &Sender<Answer>) {
    loop {
        let tile = {
            let mut jobs = queue.jobs.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if let Some(tile) = jobs.pop() {
                    break tile;
                }
                jobs = queue
                    .wake
                    .wait(jobs)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let built = sources.build(tile).map_err(|error| error.to_string());
        if sender.send((tile, built)).is_err() {
            return;
        }
    }
}

fn around(eye: Geodetic, radius_m: f64, level: u8) -> Vec<(f64, TileId)> {
    let size = 180.0 / f64::from(TileId::rows(level));
    let height = size.to_radians() * SEMI_MAJOR_AXIS_M;
    let width = height * eye.latitude_deg.to_radians().cos().max(0.01);
    let middle = TileId::containing(level, eye.latitude_deg, eye.longitude_deg);
    let (across, down) = (
        (radius_m / width) as i32 + 1,
        (radius_m / height) as i32 + 1,
    );
    (-down..=down)
        .flat_map(|south| (-across..=across).map(move |east| (east, south)))
        .filter_map(|(east, south)| {
            let distance = (f64::from(east) * width).hypot(f64::from(south) * height);
            (distance <= radius_m).then(|| Some((distance, middle.neighbor(east, south)?)))?
        })
        .collect()
}

fn wanted_tiles(eye: Geodetic, scale: f64) -> Vec<TileId> {
    let mut found = around(
        eye,
        FARTHEST_PLANT_M * scale,
        AREA_LEVEL + CHUNK_LEVELS_BELOW,
    );
    found.extend(around(
        eye,
        CARPET_END_M * scale,
        AREA_LEVEL + CARPET_LEVELS_BELOW,
    ));
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, tile)| tile).collect()
}

impl Meadow {
    pub fn start(
        folders: &MeadowFolders,
        terrain: Arc<TerrainStore>,
        colors: Arc<GroundColorStore>,
        water: Arc<WaterAtlas>,
    ) -> Result<Self, DataError> {
        let sources = Arc::new(Sources::open(folders, terrain, colors, water)?);
        let queue = Arc::new(Queue::default());
        let (sender, answers) = channel();
        for _ in 0..WORKERS {
            let (queue, sources, sender) = (queue.clone(), sources.clone(), sender.clone());
            thread::spawn(move || work(&queue, &sources, &sender));
        }
        Ok(Self {
            queue,
            answers,
            chunks: HashMap::new(),
            carpets: HashMap::new(),
            waiting: HashSet::new(),
            wanted: Vec::new(),
            shown: Vec::new(),
            shown_carpets: Vec::new(),
            center: None,
            version: 0,
            problem: None,
        })
    }

    pub fn update(
        &mut self,
        eye: DVec3,
        height_above_ground_m: f64,
        distance_scale: f64,
        shows: bool,
    ) {
        let mut changed = false;
        while let Ok((tile, answer)) = self.answers.try_recv() {
            self.waiting.remove(&tile);
            let built = answer.unwrap_or_else(|problem| {
                self.problem = Some(problem);
                if tile.level == AREA_LEVEL + CARPET_LEVELS_BELOW {
                    Built::Carpet(None)
                } else {
                    Built::Chunk(None)
                }
            });
            match built {
                Built::Chunk(chunk) => {
                    changed |= chunk.is_some();
                    self.chunks.insert(tile, chunk);
                }
                Built::Carpet(carpet) => {
                    changed |= carpet.is_some();
                    self.carpets.insert(tile, carpet);
                }
            }
        }
        let place = Geodetic::from_ecef(eye);
        let level = AREA_LEVEL + CHUNK_LEVELS_BELOW;
        let is_near_ground = shows && height_above_ground_m < SEEN_BELOW_M;
        let center = is_near_ground.then(|| {
            let tile = TileId::containing(level, place.latitude_deg, place.longitude_deg);
            (tile, (distance_scale * 20.0).round() as u32)
        });
        if center != self.center {
            self.center = center;
            self.wanted = center.map_or_else(Vec::new, |_| wanted_tiles(place, distance_scale));
            let kept: HashSet<TileId> = center
                .map_or_else(Vec::new, |_| {
                    wanted_tiles(place, distance_scale * KEPT_BEYOND)
                })
                .into_iter()
                .collect();
            self.chunks.retain(|tile, _| kept.contains(tile));
            self.carpets.retain(|tile, _| kept.contains(tile));
            let jobs: Vec<TileId> = self
                .wanted
                .iter()
                .rev()
                .filter(|tile| !self.chunks.contains_key(tile) && !self.carpets.contains_key(tile))
                .copied()
                .collect();
            let mut queued = self
                .queue
                .jobs
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            for dropped in queued.drain(..) {
                self.waiting.remove(&dropped);
            }
            let fresh: Vec<TileId> = jobs
                .into_iter()
                .filter(|tile| !self.waiting.contains(tile))
                .collect();
            self.waiting.extend(&fresh);
            queued.extend(fresh);
            drop(queued);
            self.queue.wake.notify_all();
            changed = true;
        }
        if changed {
            self.version += 1;
            self.shown = self
                .wanted
                .iter()
                .filter_map(|tile| self.chunks.get(tile)?.clone())
                .collect();
            self.shown_carpets = self
                .wanted
                .iter()
                .filter_map(|tile| self.carpets.get(tile)?.clone())
                .collect();
        }
    }

    pub fn chunks(&self) -> &[Arc<PlantChunk>] {
        &self.shown
    }

    pub fn carpets(&self) -> &[Arc<CarpetTile>] {
        &self.shown_carpets
    }

    pub fn pending(&self) -> usize {
        self.waiting.len()
    }

    pub fn signature(&self) -> u64 {
        if self.waiting.is_empty() {
            self.version
        } else {
            0
        }
    }
}
