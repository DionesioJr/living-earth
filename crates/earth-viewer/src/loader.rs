use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use earth_core::data_file::DataError;
use earth_core::ground_color::GroundColorStore;
use earth_core::ground_cover::{GroundCoverImage, GroundCoverStore};
use earth_core::mesh::{Surroundings, TerrainMesh};
use earth_core::terrain::{Heightfield, TerrainCatalog, TerrainError, TerrainStore};
use earth_core::tile::TileId;
use earth_core::water_layer::{WaterAtlas, WaterImage};
use earth_core::world_color::WorldColorStore;

const WORKERS: usize = 3;

pub type TileContent = (TerrainMesh, WaterImage, Option<GroundCoverImage>);
const METADATA_POLL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    Heights(TileId),
    Mesh(TileId),
}

pub struct LoadedTile {
    pub heights: Arc<Heightfield>,
    pub source_level: Option<u8>,
    pub generation: u64,
}

pub enum LoaderEvent {
    Loaded {
        job: Job,
        tile: LoadedTile,
        mesh: Option<Box<TileContent>>,
    },
    SourceChanged {
        generation: u64,
        catalog: TerrainCatalog,
    },
    Problem(String),
}

pub struct TerrainFolders {
    pub global: PathBuf,
    pub regions: PathBuf,
}

impl TerrainFolders {
    pub fn open(&self) -> Result<TerrainStore, TerrainError> {
        TerrainStore::open(&self.global, &self.regions)
    }

    fn world_color(&self) -> Result<Option<Arc<WorldColorStore>>, DataError> {
        let folder = std::env::var_os("EARTH_WORLD_COLOR")
            .map_or_else(|| self.global.with_file_name("ground_color"), PathBuf::from);
        Ok(WorldColorStore::open(&folder)?.map(Arc::new))
    }
}

struct Paints {
    water: Arc<WaterAtlas>,
    ground_cover: Arc<GroundCoverStore>,
    ground_color: Arc<GroundColorStore>,
    world_color: Option<Arc<WorldColorStore>>,
}

impl Paints {
    fn cover(&self, tile: TileId) -> Result<Option<GroundCoverImage>, DataError> {
        let sand = self.ground_cover.paint(tile)?;
        let painted = self.ground_color.paint(tile, sand)?;
        match &self.world_color {
            Some(world) => world.under(tile, painted),
            None => Ok(painted),
        }
    }
}

struct State {
    queue: Vec<Job>,
    in_flight: HashSet<Job>,
    store: Arc<TerrainStore>,
    generation: u64,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

pub struct Loader {
    shared: Arc<Shared>,
    events: Receiver<LoaderEvent>,
    ground_cover: Arc<GroundCoverStore>,
    ground_color: Arc<GroundColorStore>,
    world_color: Option<Arc<WorldColorStore>>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Loader {
    pub fn start(folders: TerrainFolders, store: TerrainStore, water: Arc<WaterAtlas>) -> Self {
        let (sender, events) = channel();
        let known = store.catalog().clone();
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                queue: Vec::new(),
                in_flight: HashSet::new(),
                store: Arc::new(store),
                generation: 0,
            }),
            wake: Condvar::new(),
        });
        let ground_cover = Arc::new(GroundCoverStore::open(&folders.regions).unwrap_or_else(
            |error| {
                let _ = sender.send(LoaderEvent::Problem(error.to_string()));
                GroundCoverStore::default()
            },
        ));
        let color_regions = std::env::var_os("EARTH_GROUND_COLOR")
            .map_or_else(|| folders.regions.clone(), PathBuf::from);
        let ground_color = Arc::new(GroundColorStore::open(&color_regions).unwrap_or_else(
            |error| {
                let _ = sender.send(LoaderEvent::Problem(error.to_string()));
                GroundColorStore::default()
            },
        ));
        let world_color = folders.world_color().unwrap_or_else(|error| {
            let _ = sender.send(LoaderEvent::Problem(error.to_string()));
            None
        });
        for _ in 0..WORKERS {
            let (shared, sender) = (shared.clone(), sender.clone());
            let paints = Paints {
                water: water.clone(),
                ground_cover: ground_cover.clone(),
                ground_color: ground_color.clone(),
                world_color: world_color.clone(),
            };
            thread::spawn(move || work(&shared, &sender, &paints));
        }
        let watched = shared.clone();
        thread::spawn(move || watch(&watched, &sender, &folders, known));
        Self {
            shared,
            events,
            ground_cover,
            ground_color,
            world_color,
        }
    }

    pub fn ground_color(&self) -> Arc<GroundColorStore> {
        self.ground_color.clone()
    }

    pub fn world_color_credit(&self) -> Option<&str> {
        let store = self.world_color.as_ref()?;
        Some(&store.metadata.attribution)
    }

    pub fn ground_cover(&self) -> &GroundCoverStore {
        &self.ground_cover
    }

    pub fn request(&self, jobs: Vec<Job>) {
        let mut state = self.shared.lock();
        state.queue = jobs
            .into_iter()
            .rev()
            .filter(|job| !state.in_flight.contains(job))
            .collect();
        drop(state);
        self.shared.wake.notify_all();
    }

    pub fn next_event(&self) -> Option<LoaderEvent> {
        let event = self.events.try_recv().ok()?;
        if let LoaderEvent::Loaded { job, .. } = &event {
            self.shared.lock().in_flight.remove(job);
        }
        Some(event)
    }
}

fn work(shared: &Shared, sender: &Sender<LoaderEvent>, paints: &Paints) {
    loop {
        let (job, store, generation) = {
            let mut state = shared.lock();
            let job = loop {
                match state.queue.pop() {
                    Some(job) => break job,
                    None => {
                        state = shared
                            .wake
                            .wait(state)
                            .unwrap_or_else(PoisonError::into_inner);
                    }
                }
            };
            state.in_flight.insert(job);
            (job, state.store.clone(), state.generation)
        };
        let (Job::Heights(id) | Job::Mesh(id)) = job;
        let loaded = store.load(id);
        if let Some(error) = loaded.error
            && sender
                .send(LoaderEvent::Problem(error.to_string()))
                .is_err()
        {
            return;
        }
        let mesh = matches!(job, Job::Mesh(_)).then(|| {
            let around = Surroundings::from_store(&store, id);
            let painted = paints.water.paint(id);
            if let Some(error) = painted.problem {
                let _ = sender.send(LoaderEvent::Problem(error.to_string()));
            }
            let mesh = TerrainMesh::build(id, &loaded.heightfield, &around);
            let cover = paints.cover(id).unwrap_or_else(|error| {
                let _ = sender.send(LoaderEvent::Problem(error.to_string()));
                None
            });
            Box::new((mesh, painted.image, cover))
        });
        let event = LoaderEvent::Loaded {
            job,
            tile: LoadedTile {
                heights: loaded.heightfield,
                source_level: loaded.source_level,
                generation,
            },
            mesh,
        };
        if sender.send(event).is_err() {
            return;
        }
    }
}

fn watch(
    shared: &Shared,
    sender: &Sender<LoaderEvent>,
    folders: &TerrainFolders,
    mut known: TerrainCatalog,
) {
    loop {
        thread::sleep(METADATA_POLL);
        let event = match folders.open() {
            Ok(store) => {
                if *store.catalog() == known {
                    continue;
                }
                known = store.catalog().clone();
                let mut state = shared.lock();
                state.store = Arc::new(store);
                state.generation += 1;
                LoaderEvent::SourceChanged {
                    generation: state.generation,
                    catalog: known.clone(),
                }
            }
            Err(error) => LoaderEvent::Problem(error.to_string()),
        };
        if sender.send(event).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::Path;
    use std::time::Instant;

    use earth_core::tile::TILE_SAMPLES;
    use flate2::{Compression, write::ZlibEncoder};

    use super::*;

    fn write_tile(root: &Path, tile: TileId, height: i16) {
        let folder = root.join(format!("{}/{}", tile.level, tile.x));
        std::fs::create_dir_all(&folder).unwrap();
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        let samples = height.to_le_bytes().repeat(TILE_SAMPLES * TILE_SAMPLES);
        encoder.write_all(&samples).unwrap();
        let path = folder.join(format!("{}.bin", tile.y));
        std::fs::write(path, encoder.finish().unwrap()).unwrap();
    }

    fn write_metadata(root: &Path, max_level: u8) {
        let json = format!(
            r#"{{"source":"test","attribution":"test","min_level":0,"max_level":{max_level},"tile_samples":257,"encoding":"zlib-i16le"}}"#
        );
        std::fs::write(root.join("metadata.json"), json).unwrap();
    }

    fn wait_for<T>(loader: &Loader, accept: impl Fn(LoaderEvent) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            match loader.next_event().and_then(&accept) {
                Some(value) => return value,
                None => thread::sleep(Duration::from_millis(5)),
            }
        }
        panic!("event did not arrive");
    }

    fn load(loader: &Loader, tile: TileId) -> LoadedTile {
        loader.request(vec![Job::Mesh(tile)]);
        wait_for(loader, |event| match event {
            LoaderEvent::Loaded { tile, mesh, .. } => {
                assert!(mesh.is_some());
                Some(tile)
            }
            _ => None,
        })
    }

    fn changed(loader: &Loader) -> (u64, u8) {
        wait_for(loader, |event| match event {
            LoaderEvent::SourceChanged {
                generation,
                catalog,
            } => Some((generation, catalog.layers.first()?.max_level)),
            _ => None,
        })
    }

    #[test]
    fn picks_up_terrain_and_new_levels_without_restart() {
        let root = std::env::temp_dir().join(format!("earth-viewer-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let folders = TerrainFolders {
            global: root.clone(),
            regions: root.join("regions"),
        };
        let store = folders.open().unwrap();
        let water = Arc::new(WaterAtlas::empty().unwrap());
        let loader = Loader::start(folders, store, water);
        let fine = TileId::new(1, 0, 0);
        assert_eq!(load(&loader, fine).source_level, None);

        write_tile(&root, TileId::new(0, 0, 0), 10);
        write_metadata(&root, 0);
        assert_eq!(changed(&loader), (1, 0));
        let coarse = load(&loader, fine);
        assert_eq!((coarse.source_level, coarse.generation), (Some(0), 1));
        assert_eq!(coarse.heights.at(5, 5), 10.0);

        write_tile(&root, fine, 20);
        write_metadata(&root, 1);
        assert_eq!(changed(&loader), (2, 1));
        let refined = load(&loader, fine);
        assert_eq!((refined.source_level, refined.generation), (Some(1), 2));
        assert_eq!(refined.heights.at(5, 5), 20.0);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
