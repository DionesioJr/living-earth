use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

use earth_core::buildings::BuildingStore;
use earth_core::city_details::CityDetailsStore;
use earth_core::data_file::DataError;
use earth_core::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M};
use earth_core::ground_color::{CLASS_TILE_PIXELS, COLOR_TILE_PIXELS, ColorTile, GroundColorStore};
use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;
use earth_core::vector_tiles::StreetStore;
use earth_core::vegetation::{
    Ground, Habitat, HabitatSources, ObservedGround, PlantLibrary, Tree, VegetationStore,
};
use earth_core::water_layer::WaterAtlas;
use glam::DVec3;

use super::scatter::{CHUNK_LEVELS_BELOW, Chunk, Site, chunk_variants, scatter};
use super::species::FARTHEST_PLANT_M;
use super::{MANIFEST, MODELS};
use crate::vegetation::EVERY_TREE;

const AREA_LEVEL: u8 = 14;
const CANOPY_CELLS: usize = 512;
const GRID_CELLS: f64 = 256.0;
const WET_INLAND: u8 = 90;
const SEA: u8 = 220;
const WORKERS: usize = 2;
const KEPT_AREAS: usize = 6;
const SEEN_BELOW_M: f64 = 400.0;
const KEPT_BEYOND: f64 = 1.2;
const LAWN_LIFT_M: f64 = 0.38;
const LAWN_COLOR: [f32; 3] = [0.085, 0.165, 0.035];
const UNKNOWN_COLOR: [f32; 3] = [0.07, 0.11, 0.035];

pub struct MeadowFolders {
    pub regions: PathBuf,
    pub details: PathBuf,
}

pub struct PlantChunk {
    pub anchor: TileId,
    pub chunk: Chunk,
}

struct Sources {
    terrain: Arc<TerrainStore>,
    colors: Arc<GroundColorStore>,
    details: CityDetailsStore,
    streets: StreetStore,
    buildings: BuildingStore,
    water: Arc<WaterAtlas>,
    vegetation: VegetationStore,
    variants: Vec<usize>,
    areas: Mutex<VecDeque<(TileId, Arc<Area>)>>,
}

struct Area {
    habitat: Habitat,
    canopy: Vec<bool>,
    color: Option<ColorTile>,
    ground: TileId,
    heights: Arc<earth_core::terrain::Heightfield>,
}

#[derive(Default)]
struct Queue {
    jobs: Mutex<Vec<TileId>>,
    wake: Condvar,
}

type Answer = (TileId, Result<Option<PlantChunk>, String>);

pub struct Meadow {
    queue: Arc<Queue>,
    answers: Receiver<Answer>,
    chunks: HashMap<TileId, Option<Arc<PlantChunk>>>,
    waiting: HashSet<TileId>,
    wanted: Vec<TileId>,
    shown: Vec<Arc<PlantChunk>>,
    center: Option<(TileId, u32)>,
    version: u64,
    pub problem: Option<String>,
}

fn canopy_of(tile: TileId, trees: &[Tree]) -> Vec<bool> {
    let cells = CANOPY_CELLS as f64;
    let width_m = tile.bounds().size.to_radians()
        * SEMI_MAJOR_AXIS_M
        * tile.bounds().latitude(0.5).to_radians().cos();
    let mut canopy = vec![false; CANOPY_CELLS * CANOPY_CELLS];
    for tree in trees {
        let (column, row) = (
            tree.column / GRID_CELLS * cells,
            tree.row / GRID_CELLS * cells,
        );
        let radius = tree.crown_radius_m / width_m * cells;
        let span = |middle: f64| {
            (middle - radius).max(0.0) as usize
                ..((middle + radius + 1.0).max(0.0) as usize).min(CANOPY_CELLS)
        };
        for y in span(row) {
            for x in span(column) {
                if (x as f64 + 0.5 - column).hypot(y as f64 + 0.5 - row) <= radius {
                    canopy[y * CANOPY_CELLS + x] = true;
                }
            }
        }
    }
    canopy
}

fn linear(byte: u8) -> f32 {
    let value = f32::from(byte) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn pixel(column: f64, row: f64, side: usize) -> usize {
    let index = |fraction: f64| ((fraction * side as f64).max(0.0) as usize).min(side - 1);
    index(row) * side + index(column)
}

fn observed(color: &ColorTile, column: f64, row: f64) -> Option<ObservedGround> {
    let weights = color.class_weights.as_ref()?;
    let at = pixel(column, row, CLASS_TILE_PIXELS) * 4;
    let found = weights[at..at + 4].iter().position(|weight| *weight > 127);
    Some(match found {
        Some(0) => ObservedGround::Grass,
        Some(1) => ObservedGround::Soil,
        Some(2) => ObservedGround::Concrete,
        Some(3) => ObservedGround::Sand,
        _ => ObservedGround::Asphalt,
    })
}

impl Sources {
    fn area(&self, tile: TileId) -> Result<Arc<Area>, DataError> {
        let kept = self.areas.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, area)) = kept.iter().find(|(id, _)| *id == tile) {
            return Ok(area.clone());
        }
        drop(kept);
        let area = Arc::new(self.build_area(tile)?);
        let mut kept = self.areas.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push_back((tile, area.clone()));
        while kept.len() > KEPT_AREAS {
            kept.pop_front();
        }
        Ok(area)
    }

    fn build_area(&self, tile: TileId) -> Result<Area, DataError> {
        let color = self.colors.tile(tile)?;
        let vegetation = self.vegetation.load(tile)?;
        let painted = self.water.paint(tile);
        if let Some(problem) = painted.problem {
            return Err(problem);
        }
        let water = painted.image;
        let details = if self.details.covers(tile) {
            self.details.load(tile)?
        } else {
            Default::default()
        };
        let buildings: Vec<_> = if self.buildings.covers(tile) {
            let found = self.buildings.load(tile)?.buildings;
            found.into_iter().map(|building| building.rings).collect()
        } else {
            Vec::new()
        };
        let streets = self.streets.load(tile)?.streets;
        let bounds = tile.bounds();
        let habitat = Habitat::build(
            tile,
            &HabitatSources {
                observed: &|latitude, longitude| {
                    let (column, row) = bounds.fractions(latitude, longitude);
                    observed(color.as_ref()?, column, row)
                },
                vegetation: &|latitude, longitude| {
                    let (column, row) = bounds.fractions(latitude, longitude);
                    vegetation
                        .as_ref()
                        .map_or(0, |grid| grid.kind_at(column, row))
                },
                is_water: &|latitude, longitude| {
                    let (column, row) = bounds.fractions(latitude, longitude);
                    let at = pixel(column, row, water.size) * 2;
                    water.mips[0][at] > WET_INLAND || water.mips[0][at + 1] > SEA
                },
                details: &details,
                streets: &streets,
                buildings: &buildings,
            },
        );
        let (latitude, longitude) = (bounds.latitude(0.5), bounds.longitude(0.5));
        let finest = self
            .terrain
            .catalog()
            .finest_level(latitude, longitude)
            .unwrap_or(0);
        let ground = TileId::containing(finest.min(AREA_LEVEL), latitude, longitude);
        let canopy = vegetation.map_or_else(Vec::new, |grid| {
            canopy_of(tile, &grid.plant(tile, EVERY_TREE))
        });
        Ok(Area {
            habitat,
            canopy,
            color,
            ground,
            heights: self.terrain.load(ground).heightfield,
        })
    }

    fn chunk(&self, tile: TileId) -> Result<Option<PlantChunk>, DataError> {
        let anchor = TileId::new(
            AREA_LEVEL,
            tile.x >> CHUNK_LEVELS_BELOW,
            tile.y >> CHUNK_LEVELS_BELOW,
        );
        let area = self.area(anchor)?;
        let bounds = anchor.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let chunk = scatter(&Site {
            tile,
            frame: &frame,
            ground: &|latitude, longitude| {
                let (column, row) = bounds.fractions(latitude, longitude);
                area.habitat.at(column, row)
            },
            is_under_tree: &|latitude, longitude| {
                let (column, row) = bounds.fractions(latitude, longitude);
                area.canopy
                    .get(pixel(column, row, CANOPY_CELLS))
                    .is_some_and(|covered| *covered)
            },
            height_m: &|latitude, longitude| {
                let (column, row) = bounds.fractions(latitude, longitude);
                let lift = if area.habitat.at(column, row) == Ground::Lawn {
                    LAWN_LIFT_M
                } else {
                    0.0
                };
                let (column, row) = area.ground.bounds().fractions(latitude, longitude);
                area.heights.sample(column, row) + lift
            },
            color: &|latitude, longitude, ground| {
                if ground == Ground::Lawn {
                    return LAWN_COLOR;
                }
                let (column, row) = bounds.fractions(latitude, longitude);
                area.color.as_ref().map_or(UNKNOWN_COLOR, |color| {
                    let at = pixel(column, row, COLOR_TILE_PIXELS / 2) * 4;
                    let found = &color.mips[1][at..at + 3];
                    [linear(found[0]), linear(found[1]), linear(found[2])]
                })
            },
            variants: &self.variants,
        });
        Ok(chunk.map(|chunk| PlantChunk { anchor, chunk }))
    }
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
        let chunk = sources.chunk(tile).map_err(|error| error.to_string());
        if sender.send((tile, chunk)).is_err() {
            return;
        }
    }
}

fn wanted_chunks(eye: Geodetic, radius_m: f64) -> Vec<TileId> {
    let level = AREA_LEVEL + CHUNK_LEVELS_BELOW;
    let size = 180.0 / f64::from(TileId::rows(level));
    let height = size.to_radians() * SEMI_MAJOR_AXIS_M;
    let width = height * eye.latitude_deg.to_radians().cos().max(0.01);
    let middle = TileId::containing(level, eye.latitude_deg, eye.longitude_deg);
    let (across, down) = (
        (radius_m / width) as i32 + 1,
        (radius_m / height) as i32 + 1,
    );
    let mut found: Vec<(f64, TileId)> = (-down..=down)
        .flat_map(|south| (-across..=across).map(move |east| (east, south)))
        .filter_map(|(east, south)| {
            let distance = (f64::from(east) * width).hypot(f64::from(south) * height);
            (distance <= radius_m).then(|| Some((distance, middle.neighbor(east, south)?)))?
        })
        .collect();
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
        let library = PlantLibrary::parse(MANIFEST, MODELS).expect("embedded plant models");
        let counts: Vec<usize> = library
            .kinds
            .iter()
            .map(|kind| kind.variants.len())
            .collect();
        let sources = Arc::new(Sources {
            terrain,
            colors,
            details: CityDetailsStore::open(&folders.details)?,
            streets: StreetStore::open(&folders.regions)?,
            buildings: BuildingStore::open(&folders.regions)?,
            water,
            vegetation: VegetationStore::open(&folders.regions)?,
            variants: chunk_variants(&counts),
            areas: Mutex::default(),
        });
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
            waiting: HashSet::new(),
            wanted: Vec::new(),
            shown: Vec::new(),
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
            let chunk = answer.unwrap_or_else(|problem| {
                self.problem = Some(problem);
                None
            });
            changed |= chunk.is_some();
            self.chunks.insert(tile, chunk.map(Arc::new));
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
            let radius = FARTHEST_PLANT_M * distance_scale;
            self.wanted = center.map_or_else(Vec::new, |_| wanted_chunks(place, radius));
            let kept: HashSet<TileId> = center
                .map_or_else(Vec::new, |_| wanted_chunks(place, radius * KEPT_BEYOND))
                .into_iter()
                .collect();
            self.chunks.retain(|tile, _| kept.contains(tile));
            let jobs: Vec<TileId> = self
                .wanted
                .iter()
                .rev()
                .filter(|tile| !self.chunks.contains_key(tile))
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
        }
    }

    pub fn chunks(&self) -> &[Arc<PlantChunk>] {
        &self.shown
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
