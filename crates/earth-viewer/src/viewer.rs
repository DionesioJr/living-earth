mod heights;
mod hud;
mod icons;
mod labels;
mod navigation;
mod search;
mod settings;
mod settings_view;

use std::collections::HashMap;
use std::sync::Arc;

use earth_core::airports::AirportStore;
use earth_core::buildings::{BuildingStore, Heritage, Notes};
use earth_core::city_details::CityDetailsStore;
use earth_core::collision::Shown;
use earth_core::geodesy::{Geodetic, intersect_ellipsoid, wrap_longitude};
use earth_core::lod::{self, DrawTile, LodView, TileDetail};
use earth_core::mesh::TerrainMesh;
use earth_core::railways::RailwayStore;
use earth_core::remarkable::RemarkableStore;
use earth_core::solar::{Body, SolarSystem, greenwich_sidereal_angle};
use earth_core::stars::StarCatalog;
use earth_core::streets::RoadNetwork;
use earth_core::terrain::{HIGHEST_ELEVATION_M, Heightfield, LOWEST_ELEVATION_M, TerrainCatalog};
use earth_core::tide::{EquilibriumTide, TideModel};
use earth_core::tide_atlas::TideAtlas;
use earth_core::tile::TileId;
use earth_core::time::Instant;
use earth_core::vector_tiles::StreetStore;
use earth_core::vegetation::VegetationStore;
use glam::{DVec3, Vec3};

use crate::body_style::{self, SATURN_RING_OUTER_M};
use crate::buildings;
use crate::camera::{
    Camera, CameraMode, LOW_ORBIT_TOP_M, MIN_CLEARANCE_M, Pose, VERTICAL_FOV, Viewport,
};
use crate::camera::{SolidSource, Solids};
use crate::city_details;
use crate::clock::Clock;
use crate::format;
use crate::ground_rings::GroundRings;
use crate::known_places::{self, KnownPlaces};
use crate::layers::bodies::{
    BodyInstance, KIND_EMISSIVE, KIND_GLOW, KIND_LIT, KIND_MARKER, KIND_RING,
};
use crate::layers::buildings::BuildingBlock;
use crate::layers::clouds::CloudData;
use crate::layers::facades::FacadeView;
use crate::layers::ground_plants::{FARTHEST_PLANT_M, Meadow, MeadowFolders, PlantView};
use crate::layers::near_facades::{MARGIN_M, NearFacades, NearLimits};
use crate::layers::orbits::LineVertex;
use crate::layers::shadows::{self, ShadowScene};
use crate::layers::sky;
use crate::layers::snow::SnowData;
use crate::layers::stars::StarFrame;
use crate::layers::tiles::TileMesh;
use crate::layers::water::WaterData;
use crate::loader::{Job, LoadedTile, Loader, LoaderEvent, TerrainFolders};
use crate::menu::{Action, Menu, MenuKind};
use crate::names::WorldNames;
use crate::pass_times;
use crate::places::Place;
use crate::quality::{Quality, Wanted};
use crate::railways;
use crate::remarkable::{self, CityBuildings};
use crate::renderer::{Environment, Frame, Gpu, Renderer};
use crate::search::PlaceSearch;
use crate::settings::file::Store;
use crate::settings::{Names, Sea, Shadows};
use crate::sound::{Listener, Sound, SoundSettings};
use crate::tile_stream::TileStream;
use crate::uploader::Uploader;
use crate::visibility::frustum_normals;
use crate::walker::Motion;
use crate::world_roads::WorldRoads;

pub const EXAGGERATIONS: [f64; 6] = [1.0, 2.0, 5.0, 10.0, 25.0, 50.0];
const SKY_SCALE_HEIGHT_M: f64 = 25_000.0;
const SEA_VISIBLE_BELOW_M: f64 = 15_000.0;
const SEA_HIDDEN_ABOVE_M: f64 = 120_000.0;
const DARK_WATER_HEIGHT_M: f64 = -450.0;
const AIR_HAZE_PER_M: f64 = 4.0e-6;
const DEEP_WATER_HAZE_PER_M: f64 = 9.0e-6;
const SPACE_COLOR: Vec3 = Vec3::new(0.0015, 0.002, 0.004);
const DEEP_WATER_COLOR: Vec3 = Vec3::new(0.006, 0.035, 0.075);
const DAY_HORIZON_COLOR: Vec3 = Vec3::new(0.46, 0.62, 0.80);
const NIGHT_HORIZON_COLOR: Vec3 = Vec3::new(0.006, 0.009, 0.020);
const EARTH_ROTATION_PER_FRAME: f64 = 3.0e-5;
const DEFAULT_MAX_LEVEL: u8 = 7;
const UPLOAD_BYTES_PER_FRAME: usize = 4 * 1024 * 1024;
const UPLOADS_PER_FRAME: usize = UPLOAD_BYTES_PER_FRAME / TileMesh::BYTES;
const ORBITS_HIDDEN_WITHIN_M: f64 = 3.9e7;
const TILE_CACHE_BYTES: usize = 320 * 1024 * 1024;
const CACHED_TILES: usize = TILE_CACHE_BYTES / TileMesh::BYTES;
const RING_TILES: usize = CACHED_TILES * 19 / 20;
const SECONDS_AHEAD: f64 = 8.0;
const FARTHEST_AHEAD_M: f64 = 40_000.0;
const VELOCITY_RESPONSE: f64 = 3.0;
const TURN_DEGREES_PER_SECOND: f64 = 60.0;
const CACHED_HEIGHTS: usize = 24;
const ORBIT_SEGMENTS: usize = 256;
const MARKER_BELOW_PIXELS: f64 = 3.0;
const MARKER_PIXELS: f64 = 7.0;
const DOT_PIXELS: f64 = 1.6;
const CLICK_PIXELS: f64 = 12.0;
const LABEL_UNTIL_PIXELS: f64 = 60.0;
const LABEL_SIZE: f64 = 15.0;
const STATUS_WIDTH: f64 = 460.0;
const STATUS_HEIGHT: f64 = 320.0;
const MOON_FILL: f32 = 0.015;
const BODY_FILL: f32 = 0.07;
const GLOW_RADII: f64 = 2.4;
const GLOW_DEPTH_SCALE: f32 = 0.999;
const MIN_GLOW_PIXELS: f64 = 22.0;
const PICK_STEPS: usize = 192;
const FEW_WAITING_TILES: usize = 4;

struct TileEntry {
    mesh: TileMesh,
    detail: TileDetail,
    data: LoadedTile,
    last_used: u64,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Keys {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub fast: bool,
    pub turn_left: bool,
    pub turn_right: bool,
    pub turn_up: bool,
    pub turn_down: bool,
    pub control: bool,
}

pub struct Viewer {
    pub camera: Camera,
    pub cursor: (f64, f64),
    pub text_scale: f64,
    pub frames_per_second: Option<f64>,
    pub quality: Quality,
    pub settings: Store,
    pub ui: settings::SettingsUi,
    pub menu: Option<Menu>,
    pub notice: Option<String>,
    pub clock: Clock,
    pub keys: Keys,
    pub sound: Sound,
    viewport: Viewport,
    drag: Option<navigation::Drag>,
    uses_real_sun: bool,
    pub inverts_mouse: bool,
    shows_sea: bool,
    shows_buildings: bool,
    shows_streets: bool,
    pub is_clean: bool,
    turns_earth: bool,
    last_instant: Option<Instant>,
    stars: Option<StarCatalog>,
    clouds: CloudData,
    shows_snow: bool,
    eye_light: sky::Eye,
    shows_credits: bool,
    snow: SnowData,
    menu_areas: Vec<Rect>,
    last_pose: Option<Pose>,
    velocity: DVec3,
    drawn: Vec<DrawTile>,
    exaggeration: f64,
    loader: Loader,
    roads: Option<Arc<RoadNetwork>>,
    ground_rings: GroundRings,
    uploader: Uploader,
    buildings: TileStream<CityBuildings>,
    remarkable: TileStream<RemarkableStore>,
    near_facades: NearFacades,
    city_details: TileStream<CityDetailsStore>,
    railways: TileStream<RailwayStore>,
    solids: Solids,
    airports: TileStream<AirportStore>,
    streets: TileStream<StreetStore>,
    world_roads: WorldRoads,
    vegetation: TileStream<VegetationStore>,
    meadow: Meadow,
    world_names: WorldNames,
    known_places: KnownPlaces,
    search: PlaceSearch,
    water: WaterData,
    tide_atlas: Option<TideAtlas>,
    catalog: TerrainCatalog,
    generation: u64,
    problem: Option<String>,
    tiles: HashMap<TileId, TileEntry>,
    heights: HashMap<TileId, (u64, LoadedTile)>,
    frame_number: u64,
    pending: usize,
    is_moving: bool,
    shows_orbits: bool,
    targets: Vec<Target>,
    status: Vec<hud::Line>,
    status_age: f64,
}

#[derive(Clone, Copy)]
struct Rect {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

struct Target {
    body: Body,
    x: f64,
    y: f64,
    radius: f64,
    label: Option<Rect>,
}

impl Keys {
    fn turning(self) -> (f64, f64) {
        let axis = |positive: bool, negative: bool| {
            f64::from(u8::from(positive)) - f64::from(u8::from(negative))
        };
        (
            axis(self.turn_right, self.turn_left),
            axis(self.turn_up, self.turn_down),
        )
    }

    fn motion(self) -> Motion {
        let axis = |positive: bool, negative: bool| {
            f64::from(u8::from(positive)) - f64::from(u8::from(negative))
        };
        Motion {
            forward: axis(self.forward, self.back),
            right: axis(self.right, self.left),
            up: axis(self.up, self.down),
            fast: self.fast,
        }
    }
}

impl Rect {
    fn overlaps(&self, other: &Rect) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y)
    }
}

impl Target {
    fn contains(&self, x: f64, y: f64) -> bool {
        (self.x - x).hypot(self.y - y) <= self.radius.max(CLICK_PIXELS)
            || self.label.is_some_and(|label| label.contains(x, y))
    }
}

impl Viewer {
    pub fn new(
        folders: TerrainFolders,
        camera: Camera,
        clock: Clock,
        exaggeration: f64,
    ) -> Result<Self, String> {
        let store = folders.open().map_err(|error| error.to_string())?;
        let details_folder = city_details::regions_folder(&folders.regions);
        let heritage = Heritage::open(&details_folder).map_err(|error| error.to_string())?;
        let heights_folder = buildings::data_folder(&folders.regions);
        let buildings = BuildingStore::open_split(&folders.regions, &heights_folder)
            .and_then(|store| store.with_lots(&buildings::lots_folder(&folders.regions)))
            .map_err(|error| error.to_string())?
            .with_heritage(heritage)
            .with_notes(
                Notes::open(&buildings::notes_folder(&folders.regions))
                    .map_err(|error| error.to_string())?,
            );
        let remarkable = RemarkableStore::open(&remarkable::regions_folder(&folders.regions))
            .map_err(|error| error.to_string())?;
        let railways = RailwayStore::open(&railways::regions_folder(&folders.regions))
            .map_err(|error| error.to_string())?;
        let buildings = CityBuildings {
            store: buildings,
            replaced: railways.replaced_with(&remarkable.replaced()),
            details: CityDetailsStore::open(&details_folder).map_err(|error| error.to_string())?,
        };
        let city_details =
            CityDetailsStore::open(&details_folder).map_err(|error| error.to_string())?;
        let airports = AirportStore::open(&folders.regions).map_err(|error| error.to_string())?;
        let streets = StreetStore::open(&crate::streets::regions_folder(&folders.regions))
            .map_err(|error| error.to_string())?;
        let vegetation =
            VegetationStore::open(&folders.regions).map_err(|error| error.to_string())?;
        let folders_places = folders.global.with_file_name("places").join("search");
        let world_names = WorldNames::start(&folders.global.with_file_name("places"))
            .map_err(|error| error.to_string())?;
        let data = folders.global.parent().unwrap_or(&folders.global);
        let landmarks = known_places::regions_folder(&folders.regions);
        let water = WaterData::open(data).map_err(|error| error.to_string())?;
        let tide_atlas = TideAtlas::open(&data.join("tides")).map_err(|error| error.to_string())?;
        let stars = StarCatalog::open(&data.join("stars")).map_err(|error| error.to_string())?;
        let clouds = CloudData::start(data);
        let snow = SnowData::start(data);
        let ground = Arc::new(folders.open().map_err(|error| error.to_string())?);
        let world_roads =
            WorldRoads::open(data, &streets, &ground).map_err(|error| error.to_string())?;
        let catalog = store.catalog().clone();
        let solids = SolidSource::open(&folders.regions, &details_folder)
            .map_err(|error| error.to_string())?;
        let sound = Sound::new(data, &folders.regions);
        let meadow_folders = MeadowFolders {
            regions: folders.regions.clone(),
            details: details_folder.clone(),
        };
        let roads = ground.roads().cloned();
        let loader = Loader::start(folders, store, water.atlas.clone());
        let colors = loader.ground_color();
        let meadow = Meadow::start(&meadow_folders, ground.clone(), colors, water.atlas.clone())
            .map_err(|error| error.to_string())?;
        Ok(Self {
            camera,
            cursor: (0.0, 0.0),
            text_scale: 1.0,
            frames_per_second: None,
            quality: Quality::new(Wanted::from(&Store::in_memory().current)),
            settings: Store::in_memory(),
            ui: Default::default(),
            menu: None,
            notice: None,
            clock,
            keys: Keys::default(),
            sound,
            viewport: Viewport::default(),
            drag: None,
            uses_real_sun: true,
            inverts_mouse: false,
            shows_sea: true,
            shows_buildings: true,
            shows_streets: true,
            is_clean: false,
            turns_earth: true,
            last_instant: None,
            stars,
            clouds,
            shows_snow: true,
            eye_light: sky::Eye::default(),
            shows_credits: false,
            snow,
            menu_areas: Vec::new(),
            last_pose: None,
            velocity: DVec3::ZERO,
            drawn: Vec::new(),
            exaggeration,
            catalog,
            ground_rings: GroundRings::start(loader.ground_color()),
            loader,
            roads,
            uploader: Uploader::start(),
            near_facades: NearFacades::start(buildings.style_book().clone()),
            buildings: TileStream::start(buildings, ground.clone()),
            remarkable: TileStream::start(remarkable, ground.clone()),
            city_details: TileStream::start(city_details, ground.clone()),
            railways: TileStream::start(railways, ground.clone()),
            solids: Solids::start(solids, ground.clone()),
            airports: TileStream::start(airports, ground.clone()),
            streets: TileStream::start(streets, ground.clone()),
            world_roads,
            vegetation: TileStream::start(vegetation, ground),
            meadow,
            world_names,
            search: PlaceSearch::start(folders_places, landmarks.clone()),
            known_places: KnownPlaces::start(landmarks),
            water,
            tide_atlas,
            generation: 0,
            problem: None,
            tiles: HashMap::new(),
            heights: HashMap::new(),
            frame_number: 0,
            pending: usize::MAX,
            is_moving: true,
            shows_orbits: true,
            targets: Vec::new(),
            status: Vec::new(),
            status_age: f64::INFINITY,
        })
    }

    pub fn travel_to(&mut self, body: Body) {
        self.enter_orbit_for_travel();
        self.camera.fly_to_body(body, &self.current_system());
    }

    pub fn show_system(&mut self) {
        self.enter_orbit_for_travel();
        self.camera.fly_to_system(&self.current_system());
    }

    pub fn go_to(&mut self, latitude: f64, longitude: f64, altitude: Option<f64>) {
        let system = self.current_system();
        self.enter_orbit_for_travel();
        self.camera
            .fly_to_coordinates(latitude, longitude, altitude, &system);
    }

    pub fn visit(&mut self, place: &Place) {
        let system = self.current_system();
        self.enter_orbit_for_travel();
        self.camera.fly_to_place(place, &system);
    }

    fn start_tour(&mut self) {
        let system = self.current_system();
        self.enter_orbit_for_travel();
        self.camera.fly_to_tour(&system);
    }

    pub fn enter_mode(&mut self, mode: CameraMode) {
        if self.camera.body() != Body::Earth {
            self.notice = Some("Os modos de câmera funcionam na Terra. Tecla T volta".to_owned());
            return;
        }
        if let Some(pose) = self.last_pose
            && mode != self.camera.mode()
        {
            let (latitude, longitude) = if self.camera.mode() == CameraMode::Orbit {
                self.camera.focus()
            } else {
                (pose.geodetic.latitude_deg, pose.geodetic.longitude_deg)
            };
            let ground = self.elevation(latitude, longitude).unwrap_or(0.0);
            self.camera
                .enter_mode(mode, &pose, ground * self.exaggeration);
        }
    }

    fn enter_orbit_for_travel(&mut self) {
        if self.camera.mode() != CameraMode::Orbit {
            self.enter_mode(CameraMode::Orbit);
        }
    }

    pub fn cycle_mode(&mut self) {
        self.enter_mode(match self.camera.mode() {
            CameraMode::Orbit => CameraMode::Free,
            CameraMode::Free => CameraMode::Ground,
            CameraMode::Ground => CameraMode::Helicopter,
            CameraMode::Helicopter => CameraMode::Orbit,
        });
    }

    pub fn perform(&mut self, action: Action) {
        self.menu = None;
        self.notice = None;
        if matches!(action, Action::OpenPlaces) {
            self.ui.panel = None;
        }
        match action {
            Action::OpenPlaces => self.open_search(""),
            Action::EnterMode(mode) => self.enter_mode(mode),
            Action::ToggleRealSun => self.uses_real_sun = !self.uses_real_sun,
            Action::ToggleSea => self.shows_sea = !self.shows_sea,
            Action::ToggleBuildings => self.shows_buildings = !self.shows_buildings,
            Action::ToggleVegetation => self.toggle_trees(),
            Action::ToggleShadows => self.toggle_shadows(),
            Action::ToggleFacades => self.toggle_facades(),
            Action::ToggleStreets => self.shows_streets = !self.shows_streets,
            Action::ToggleOcclusion => self.toggle_occlusion(),
            Action::ToggleNames => self.toggle_names(),
            Action::ToggleClouds => self.toggle_clouds(),
            Action::ToggleSnow => self.shows_snow = !self.shows_snow,
            Action::TogglePhysicalSky => self.toggle_physical_sky(),
            Action::ToggleWaves => self.toggle_waves(),
            Action::ToggleSound => self.toggle_sound(),
            Action::CycleVolume => self.cycle_volume(),
            Action::ToggleCredits => self.shows_credits = !self.shows_credits,
            Action::ToggleUpscaling => self.toggle_upscaling(),
            Action::ToggleEarthTurning => self.turns_earth = !self.turns_earth,
            Action::CycleQuality => self.cycle_profile(),
            Action::OpenSettings => self.open_settings(),
            Action::ToggleOrbits => self.shows_orbits = !self.shows_orbits,
            Action::CycleExaggeration => self.cycle_exaggeration(),
            Action::ReturnToNow => self.clock.return_to_now(),
            Action::Reset => self.reset(),
            Action::ToggleInvertedMouse => self.inverts_mouse = !self.inverts_mouse,
            Action::ShowSystem => self.show_system(),
            Action::TravelTo(body) => self.travel_to(body),
            Action::Visit(place) => self.visit(place),
            Action::StartTour => self.start_tour(),
            Action::Arrive(sight) => self.arrive(sight),
        }
    }

    fn reset(&mut self) {
        self.exaggeration = EXAGGERATIONS[0];
        self.uses_real_sun = true;
        self.clock.return_to_now();
    }

    pub fn move_menu_selection(&mut self, step: isize) {
        let state = self.menu_state();
        if let Some(menu) = &mut self.menu {
            let count = menu.items(&state).len();
            menu.move_selection(step, count);
        }
    }

    pub fn confirm_menu(&mut self) {
        let Some(menu) = &self.menu else {
            return;
        };
        if menu.kind == MenuKind::Places
            && let Ok((latitude, longitude, altitude)) = format::parse_destination(&menu.text)
        {
            self.menu = None;
            self.notice = None;
            self.go_to(latitude, longitude, altitude);
            return;
        }
        let action = menu
            .items(&self.menu_state())
            .get(menu.selected)
            .map(|item| item.action);
        if let Some(action) = action {
            self.perform(action);
        }
    }

    pub fn click_menu(&mut self) {
        let (x, y) = self.cursor;
        let clicked = self.menu_areas.iter().position(|area| area.contains(x, y));
        match (&mut self.menu, clicked) {
            (Some(menu), Some(index)) => {
                menu.selected = index;
                if let Some(item) = self
                    .menu
                    .as_ref()
                    .and_then(|menu| menu.items(&self.menu_state()).into_iter().nth(index))
                {
                    self.perform(item.action);
                }
            }
            _ => self.menu = None,
        }
    }

    pub fn body_under_cursor(&self) -> Option<Body> {
        let (x, y) = self.cursor;
        self.targets
            .iter()
            .filter(|target| target.contains(x, y))
            .min_by(|a, b| a.radius.total_cmp(&b.radius))
            .map(|target| target.body)
    }

    pub fn load_summary(&self) -> String {
        let triangles: usize = self
            .drawn
            .iter()
            .map(|tile| TerrainMesh::surface_index_count(tile.stride) / 3)
            .sum();
        let building_triangles: usize = self
            .buildings
            .drawn()
            .map(BuildingBlock::triangle_count)
            .sum();
        format!(
            "Alcance: {}%, resolução: {}%, plantas do chão: {} até {} m, blocos desenhados: {}, blocos em cache: {}, triângulos: {} milhões, prédios: {} milhões, blocos de prédios e ruas processados: {}",
            format::number(self.quality.reach() * 100.0, 0),
            format::number(self.quality.render_scale() * 100.0, 0),
            format::number(self.ground_plants().density, 1),
            format::number(self.ground_plants().reach * FARTHEST_PLANT_M, 0),
            self.drawn.len(),
            self.tiles.len(),
            format::number(triangles as f64 / 1.0e6, 1),
            format::number(building_triangles as f64 / 1.0e6, 1),
            self.buildings.loaded_count()
                + self.streets.loaded_count()
                + self.world_roads.loaded_count()
        )
    }

    fn current_system(&self) -> SolarSystem {
        SolarSystem::at(self.clock.now(), 0)
    }

    pub fn observe_rate(&mut self, frames_per_second: f64) {
        self.frames_per_second = Some(frames_per_second);
        self.watch_rate(frames_per_second);
        let waiting =
            self.buildings.pending() + self.streets.pending() + self.world_roads.pending();
        let eye = self.last_pose.map_or(DVec3::ZERO, |pose| pose.eye);
        self.quality
            .observe(frames_per_second, waiting > FEW_WAITING_TILES, eye);
    }

    pub fn is_idle(&self) -> bool {
        let time_is_running_fast = !self.clock.is_live() && !self.clock.is_paused();
        let has_waves = self.shows_sea
            && self
                .last_pose
                .is_some_and(|pose| self.water.is_animated(pose.geodetic));
        self.is_settled() && !self.is_moving && !time_is_running_fast && !has_waves
    }

    pub fn is_settled(&self) -> bool {
        self.pending == 0 && !self.ground_rings.is_loading()
    }

    pub fn has_relief(&self) -> bool {
        self.tiles
            .values()
            .any(|tile| tile.data.source_level.is_some())
    }

    fn cycle_exaggeration(&mut self) {
        self.exaggeration = EXAGGERATIONS
            .into_iter()
            .find(|factor| *factor > self.exaggeration)
            .unwrap_or(EXAGGERATIONS[0]);
    }

    pub fn frame(
        &mut self,
        gpu: &Gpu,
        renderer: &mut Renderer,
        target: &wgpu::TextureView,
        seconds: f64,
    ) -> Result<(), String> {
        pass_times::begin_frame();
        self.frame_number += 1;
        self.receive(gpu);
        self.status_age += seconds;
        self.apply_settings();
        let graphics = self.settings.current.graphics;

        pass_times::lap("receber blocos");
        self.clock.advance(seconds);
        self.water
            .advance(seconds, self.last_pose.map(|pose| pose.geodetic));
        let instant = self.clock.now();
        self.turn_earth_below(instant);
        let is_far_from_earth = self
            .last_pose
            .is_none_or(|last| last.eye.length() > ORBITS_HIDDEN_WITHIN_M);
        let segments = if self.shows_orbits && is_far_from_earth {
            ORBIT_SEGMENTS
        } else {
            0
        };
        let system = SolarSystem::at(instant, segments);
        let on_earth = self.camera.body() == Body::Earth;
        let focus = on_earth.then(|| self.camera.focus());
        let (ground, surface) = focus.map_or((0.0, 0.0), |(latitude, longitude)| {
            let ground = self.elevation(latitude, longitude).unwrap_or(0.0);
            (
                ground * self.exaggeration,
                self.surface_below(latitude, longitude),
            )
        });
        let (width, height) = renderer.size();
        self.viewport = Viewport { width, height };
        self.steer_with_arrows(seconds);
        self.change_camera(|camera, scene| camera.animate(seconds, scene));
        if let Some(mut walker) = self.camera.flying_walker() {
            walker.fly_helicopter(seconds, self.keys.motion(), |latitude, longitude| {
                self.surface_below(latitude, longitude)
            });
            self.camera.follow(walker);
        } else {
            self.camera
                .update(seconds, ground, surface, self.keys.motion());
        }
        pass_times::lap("câmera");
        if on_earth {
            let shown = Shown {
                buildings: self.shows_buildings,
                details: self.shows_streets,
                trees: graphics.trees,
            };
            let world = self
                .solids
                .world(self.camera.focus(), shown, self.exaggeration);
            self.change_camera(|camera, scene| camera.collide(&world, seconds, scene));
        }
        pass_times::lap("colisão");
        let pose = self.camera.pose(&system, |latitude, longitude| {
            self.floor_below(latitude, longitude)
        });
        self.is_moving = self.keys != Keys::default()
            || self.camera.is_animating()
            || self.last_pose.is_none_or(|last| {
                last.eye.distance(pose.eye) > clock_drift_tolerance(&pose)
                    || last.forward.distance(pose.forward) > 1.0e-7
            });
        if let Some(last) = self.last_pose
            && seconds > 0.0
        {
            let blend = 1.0 - (-VELOCITY_RESPONSE * seconds).exp();
            let velocity = (pose.eye - last.eye) / seconds;
            self.velocity += (velocity - self.velocity) * blend;
        }
        self.last_pose = Some(pose);
        let eye = pose.geodetic;
        let floor = self.floor_below(eye.latitude_deg, eye.longitude_deg);
        let clearance = (eye.height_m - floor).max(MIN_CLEARANCE_M);

        pass_times::lap("posição");
        let mut environment = self.environment(&system, &pose);
        self.sound.settings = SoundSettings::at(self.settings.current.sound_volume);
        self.sound.hear(Listener {
            latitude_deg: eye.latitude_deg,
            longitude_deg: eye.longitude_deg,
            altitude_m: if on_earth {
                eye.height_m
            } else {
                f64::INFINITY
            },
            height_above_ground_m: clearance / self.exaggeration,
            is_underwater: environment.is_underwater,
            sun_elevation_deg: eye.up().dot(environment.sun_direction).asin().to_degrees(),
        });
        pass_times::lap("ambiente e som");
        let pixels_per_radian = renderer.pixels_per_radian();
        let earth_radius_pixels =
            Body::Earth.mean_radius_m() / pose.eye.length() * pixels_per_radian;
        let mut casting = Vec::new();
        let selection = if earth_radius_pixels >= MARKER_BELOW_PIXELS {
            let view = LodView {
                eye: pose.eye,
                ahead: pose.eye
                    + (self.velocity * SECONDS_AHEAD).clamp_length_max(FARTHEST_AHEAD_M),
                frustum_normals: frustum_normals(&pose, width / height),
                pixels_per_radian,
                exaggeration: self.exaggeration,
                ground_height_m: floor / self.exaggeration,
                occluder_height_m: if environment.sea >= 1.0 {
                    DARK_WATER_HEIGHT_M
                } else {
                    LOWEST_ELEVATION_M
                },
                capacity: RING_TILES,
            };
            let detail = |tile| self.tiles.get(&tile).map(|entry| &entry.detail);
            let selection = lod::select(&view, detail, |tile| self.can_refine(tile));
            if graphics.shadows == Shadows::Complete && shadows::casting_range_m(clearance) > 0.0 {
                let around = LodView {
                    frustum_normals: [DVec3::ZERO; 5],
                    ..view
                };
                casting = lod::select(&around, detail, |tile| self.can_refine(tile)).draw;
            }
            selection
        } else {
            lod::Selection::default()
        };
        for tile in selection
            .kept
            .iter()
            .chain(casting.iter().map(|tile| &tile.id))
        {
            if let Some(entry) = self.tiles.get_mut(tile) {
                entry.last_used = self.frame_number;
            }
        }

        pass_times::lap("escolha do relevo");
        let cursor_point = on_earth
            .then(|| self.pick(&pose, self.cursor, f64::NEG_INFINITY))
            .flatten();
        pass_times::lap("cursor");
        let mut jobs = Vec::new();
        for (latitude, longitude) in focus
            .into_iter()
            .chain(cursor_point.map(|p| (p.latitude_deg, p.longitude_deg)))
        {
            let level = self.finest_level(latitude, longitude);
            let tile = TileId::containing(level, latitude, longitude);
            match self.heights.get_mut(&tile) {
                Some((used, data)) if data.generation == self.generation => {
                    *used = self.frame_number;
                }
                _ => jobs.push(Job::Heights(tile)),
            }
        }
        let stale = selection.kept.iter().filter(|tile| {
            self.tiles
                .get(tile)
                .is_some_and(|entry| entry.data.generation != self.generation)
        });
        let wanted = selection.missing.iter().chain(stale);
        let uploading = wanted
            .clone()
            .filter(|tile| self.uploader.is_uploading(**tile))
            .count();
        jobs.extend(
            wanted
                .filter(|tile| !self.uploader.is_uploading(**tile))
                .map(|tile| Job::Mesh(*tile)),
        );
        self.drawn = selection.draw;
        pass_times::lap("pedidos de relevo");
        let normals = frustum_normals(&pose, width / height);
        let reach = self.quality.reach();
        let reductions = self.quality.reductions();
        self.buildings.update(
            gpu,
            pose.eye,
            &normals,
            reach,
            reductions,
            self.shows_buildings && on_earth,
        );
        pass_times::lap("fluxo dos prédios");
        self.remarkable.update(
            gpu,
            pose.eye,
            &normals,
            reach,
            reductions,
            self.shows_buildings && on_earth,
        );
        pass_times::lap("fluxo dos notáveis");
        let facade_quality = self.facade_quality(reach);
        let has_relief =
            self.facade_detail().0 && self.shows_buildings && on_earth && self.exaggeration == 1.0;
        let near_limits = NearLimits::new(
            facade_quality.geometry_limits().filter(|_| has_relief),
            facade_quality.roof_limits(reach).filter(|_| has_relief),
        );
        let relief_range = near_limits
            .roofs
            .map_or(facade_quality.geometry_m, |(range, _)| range)
            + MARGIN_M;
        self.near_facades.update(
            gpu,
            pose.eye,
            self.buildings.casters(pose.eye, relief_range),
            near_limits,
        );
        pass_times::lap("fachadas próximas");
        self.city_details.update(
            gpu,
            pose.eye,
            &normals,
            reach,
            reductions,
            self.shows_streets && on_earth,
        );
        pass_times::lap("fluxo do piso");
        self.railways.update(
            gpu,
            pose.eye,
            &normals,
            reach * railways::QUALITY.distance,
            reductions,
            self.shows_streets && on_earth,
        );
        pass_times::lap("fluxo dos trilhos");
        self.solids.update(gpu, pose.eye, on_earth);
        pass_times::lap("fluxo dos sólidos");
        self.airports.update(
            gpu,
            pose.eye,
            &normals,
            reach,
            reductions,
            self.shows_streets && on_earth,
        );
        let needs_streets = self.shows_streets || self.settings.current.names == Names::All;
        self.streets.update(
            gpu,
            pose.eye,
            &normals,
            reach,
            reductions,
            needs_streets && on_earth,
        );
        self.world_roads.update(
            gpu,
            pose.eye,
            &normals,
            reach,
            reductions,
            needs_streets && on_earth,
        );
        pass_times::lap("fluxo das ruas");
        self.vegetation.update(
            gpu,
            pose.eye,
            &normals,
            graphics.tree_reach(reach),
            reductions,
            graphics.trees && on_earth,
        );
        pass_times::lap("fluxo das árvores");
        let plants = self.ground_plants();
        self.meadow.update(
            pose.eye,
            clearance,
            plants.reach,
            plants.density > 0.0 && on_earth,
        );
        if let Some(problem) = self.meadow.problem.take() {
            self.problem = Some(problem);
        }
        pass_times::lap("fluxo do capim");
        self.world_names
            .receive(self.last_pose.map(|pose| pose.geodetic));
        self.known_places.receive();
        self.receive_search();
        self.clouds.receive();
        self.snow.receive();
        self.pending = jobs.len()
            + uploading
            + self.buildings.pending()
            + self.remarkable.pending()
            + self.near_facades.pending()
            + self.city_details.pending()
            + self.railways.pending()
            + self.solids.pending()
            + self.airports.pending()
            + self.streets.pending()
            + self.world_roads.pending()
            + self.vegetation.pending()
            + self.meadow.pending()
            + usize::from(self.world_names.is_loading())
            + usize::from(self.water.is_loading_names())
            + usize::from(self.known_places.is_loading())
            + usize::from(self.search.is_loading())
            + usize::from(self.clouds.is_loading())
            + usize::from(self.snow.is_loading());
        self.loader.request(jobs);
        self.evict();

        pass_times::lap("pedidos gerais");
        let above_sea = if environment.sea > 0.0 {
            (eye.height_m - environment.sea_level).max(MIN_CLEARANCE_M)
        } else {
            f64::INFINITY
        };
        let size = (width, height);
        self.targets = find_targets(&system, &pose, self.camera.body(), size, self.text_scale);
        if environment.sky * environment.daylight > 0.25 {
            self.targets
                .retain(|target| matches!(target.body, Body::Sun | Body::Moon));
        }
        let (bodies, overlays) = body_instances(&system, &pose, &self.targets, pixels_per_radian);
        let nearest = system
            .bodies
            .iter()
            .filter(|(body, _)| *body != Body::Earth)
            .map(|(body, position)| position.distance(pose.eye) - body.mean_radius_m())
            .fold(clearance, f64::min);
        let hud = self.hud(cursor_point, &pose, &system, size);

        pass_times::lap("nomes e textos");
        let (stars, clouds) = if environment.is_underwater {
            (None, None)
        } else {
            let stars = self.stars.as_ref().and_then(|catalog| {
                StarFrame::new(
                    catalog,
                    &system,
                    instant,
                    eye,
                    environment.sky,
                    self.uses_real_sun,
                )
            });
            let clouds = self
                .cloud_detail()
                .filter(|_| earth_radius_pixels >= MARKER_BELOW_PIXELS)
                .and_then(|detail| {
                    self.clouds
                        .frame(instant, pose.eye, self.exaggeration, reach, detail)
                });
            (stars, clouds)
        };
        let shows_sea_ice = self.shows_sea && !environment.is_underwater;
        let overcast = clouds
            .as_ref()
            .map_or(0.0, |clouds| clouds.overcast_over(&eye));
        let (sun, moon, real) = (
            environment.sun_direction,
            environment.moon,
            environment.uses_real_sun,
        );
        environment.light = self
            .eye_light
            .watch(sun, moon, real, eye, overcast, seconds);
        let snow = self
            .shows_snow
            .then(|| {
                self.snow
                    .frame(instant, eye, self.exaggeration, shows_sea_ice)
            })
            .flatten();
        pass_times::lap("nuvens, luz e neve");
        let occlusion =
            (graphics.occlusion && on_earth && !environment.is_underwater).then_some(reach);
        let range = shadows::casting_range_m(clearance);
        let shadows = self.shadow_reach().map(|(reach, is_complete)| ShadowScene {
            terrain: casting
                .iter()
                .map(|tile| (&self.tiles[&tile.id].mesh, *tile))
                .collect(),
            buildings: self.buildings.casters(pose.eye, range),
            near_facades: self.near_facades.view(pose.eye),
            city_details: self.city_details.casters(pose.eye, range),
            railways: self.railways.casters(pose.eye, range),
            remarkable: self.remarkable.casters(pose.eye, range),
            vegetation: {
                let mut casters = settings::tree_casters(
                    &self.vegetation,
                    is_complete && graphics.trees,
                    pose.eye,
                    range,
                );
                casters.signature ^= self.meadow.signature();
                casters
            },
            height_above_ground_m: clearance,
            exaggeration: self.exaggeration,
            reach,
        });
        pass_times::lap("lista das sombras");
        let (shows_facades, facade_reach) = self.facade_detail();
        let ground = self.ground_rings.frame(eye);
        if let Some(problem) = self.ground_rings.problem.take() {
            self.problem = Some(problem);
        }
        let frame = Frame {
            render_scale: self.quality.render_scale(),
            occlusion,
            shadows,
            ground,
            stars,
            clouds,
            snow,
            pose,
            near: (nearest.min(above_sea) * 0.1)
                .clamp(0.15, 1.0e6)
                .min(self.camera.near_limit_m()),
            environment,
            exaggeration: self.exaggeration,
            tiles: self
                .drawn
                .iter()
                .map(|tile| (&self.tiles[&tile.id].mesh, *tile))
                .collect(),
            city_details: self
                .city_details
                .drawn()
                .chain(self.world_roads.furniture().filter(|_| self.shows_streets))
                .collect(),
            railways: self.railways.drawn().collect(),
            remarkable: self.remarkable.drawn().collect(),
            airports: self.airports.drawn().collect(),
            streets: self
                .streets
                .drawn()
                .filter_map(|block| block.ribbons.as_ref())
                .chain(self.world_roads.ribbons())
                .filter(|_| self.shows_streets)
                .collect(),
            world_roads: self
                .world_roads
                .lines()
                .filter(|_| self.shows_streets)
                .collect(),
            buildings: self.buildings.drawn().collect(),
            facades: FacadeView {
                styles: self.buildings.source().styles(),
                shown: shows_facades,
                reach: facade_reach,
                quality: facade_quality,
                near: self.near_facades.view(pose.eye),
            },
            vegetation: self.vegetation.drawn().collect(),
            plants: PlantView {
                chunks: self.meadow.chunks(),
                carpets: self.meadow.carpets(),
                reach: plants.reach,
                density: plants.density,
            },
            bodies,
            overlays,
            lines: orbit_lines(&system, &pose),
            labels: if self.is_clean {
                Vec::new()
            } else {
                hud.labels
            },
            panels: if self.is_clean {
                Vec::new()
            } else {
                hud.panels
            },
        };
        pass_times::lap("montagem do quadro");
        renderer.render(gpu, target, &frame)
    }

    fn turn_earth_below(&mut self, instant: Instant) {
        let before = self.last_instant.replace(instant);
        if let (true, Some(before), Some(pose)) = (self.turns_earth, before, self.last_pose) {
            let turn = greenwich_sidereal_angle(instant) - greenwich_sidereal_angle(before);
            let turn = wrap_longitude(turn.to_degrees());
            let followed = self.camera.stay_among_stars(turn, pose.geodetic.height_m);
            self.last_pose = Some(pose.turned_west(followed));
        }
    }

    fn finest_level(&self, latitude: f64, longitude: f64) -> u8 {
        self.catalog
            .finest_level(latitude, longitude)
            .unwrap_or(DEFAULT_MAX_LEVEL)
    }

    fn can_refine(&self, tile: TileId) -> bool {
        if self.catalog.layers.is_empty() {
            tile.level < DEFAULT_MAX_LEVEL
        } else {
            self.catalog.can_refine(tile)
        }
    }

    fn drawn_tile_at(&self, latitude: f64, longitude: f64) -> Option<(TileId, &LoadedTile)> {
        self.drawn
            .iter()
            .map(|tile| tile.id)
            .find(|id| TileId::containing(id.level, latitude, longitude) == *id)
            .and_then(|id| Some((id, &self.tiles.get(&id)?.data)))
    }

    fn floor_below(&self, latitude: f64, longitude: f64) -> f64 {
        let measured = self.elevation(latitude, longitude).unwrap_or(0.0);
        let drawn = self
            .drawn_tile_at(latitude, longitude)
            .map_or(measured, |(id, data)| {
                sample(id, &data.heights, latitude, longitude)
            });
        measured.max(drawn) * self.exaggeration
    }

    fn tides(&self) -> &dyn TideModel {
        match &self.tide_atlas {
            Some(atlas) => atlas,
            None => &EquilibriumTide,
        }
    }

    fn surface_below(&self, latitude: f64, longitude: f64) -> f64 {
        let eye_m = self.last_pose.map_or(f64::INFINITY, |last| {
            last.geodetic.height_m / self.exaggeration
        });
        let road = self.roads.as_ref().and_then(|roads| {
            let road = roads.road_at(latitude, longitude, eye_m)?;
            Some((road.height_m - road.lift_m) * self.exaggeration + road.lift_m)
        });
        let floor = self.floor_below(latitude, longitude);
        let floor = road.map_or(floor, |road| floor.max(road));
        if self.shows_sea && floor < 0.0 {
            let tide = self.tides().height_m(latitude, longitude, self.clock.now());
            floor.max(tide)
        } else {
            floor
        }
    }

    fn environment(&self, system: &SolarSystem, pose: &Pose) -> Environment {
        let eye = pose.geodetic;
        let sun_direction = system.position(Body::Sun).normalize();
        let daylight = if self.uses_real_sun {
            smoothstep(-0.14, 0.16, eye.up().dot(sun_direction))
        } else {
            1.0
        };
        let sea_level =
            self.tides()
                .height_m(eye.latitude_deg, eye.longitude_deg, self.clock.now());
        let is_underwater = eye.height_m < sea_level
            && self
                .elevation(eye.latitude_deg, eye.longitude_deg)
                .is_some_and(|height| height < 0.0);
        let sky = if is_underwater {
            0.0
        } else {
            (-eye.height_m.max(0.0) / SKY_SCALE_HEIGHT_M).exp()
        };
        let sea_fade = 1.0 - smoothstep(SEA_VISIBLE_BELOW_M, SEA_HIDDEN_ABOVE_M, eye.height_m);
        let (haze_color, haze_density, background) = if is_underwater {
            (DEEP_WATER_COLOR, DEEP_WATER_HAZE_PER_M, DEEP_WATER_COLOR)
        } else {
            let color = NIGHT_HORIZON_COLOR.lerp(DAY_HORIZON_COLOR, daylight as f32);
            (color, sky * AIR_HAZE_PER_M, SPACE_COLOR)
        };
        let moon = system.position(Body::Moon).normalize();
        let moon_light = (1.0 - moon.dot(sun_direction)) / 2.0;
        Environment {
            moon: moon.as_vec3().extend(moon_light as f32),
            waves: self
                .water
                .waves(eye, pose.eye, self.quality.reach())
                .switched(self.settings.current.graphics.sea == Sea::Complete),
            sun_direction,
            uses_real_sun: self.uses_real_sun && !is_underwater,
            daylight,
            sky,
            is_underwater,
            sea: if self.shows_sea && !is_underwater {
                sea_fade
            } else {
                0.0
            },
            sea_level,
            haze_color,
            haze_density,
            background,
            physical_sky: (self.settings.current.graphics.physical_sky && !is_underwater)
                .then(|| self.quality.reach()),
            light: sky::Light::default(),
        }
    }

    fn receive(&mut self, gpu: &Gpu) {
        while let Some(uploaded) = self.uploader.next_finished() {
            let entry = TileEntry {
                mesh: uploaded.mesh,
                detail: uploaded.detail,
                data: uploaded.tile,
                last_used: self.frame_number,
            };
            self.tiles.insert(uploaded.id, entry);
        }
        let mut uploads = 0;
        while uploads < UPLOADS_PER_FRAME {
            match self.loader.next_event() {
                Some(LoaderEvent::Loaded {
                    job: Job::Mesh(id),
                    tile,
                    mesh: Some(mesh),
                }) => {
                    uploads += 1;
                    self.uploader.upload(gpu, id, tile, mesh);
                }
                Some(LoaderEvent::Loaded {
                    job: Job::Heights(id) | Job::Mesh(id),
                    tile,
                    ..
                }) => {
                    self.heights.insert(id, (self.frame_number, tile));
                }
                Some(LoaderEvent::SourceChanged {
                    generation,
                    catalog,
                }) => {
                    self.generation = generation;
                    self.catalog = catalog;
                    self.problem = None;
                    self.heights.clear();
                }
                Some(LoaderEvent::Problem(problem)) => {
                    if self.problem.as_ref() != Some(&problem) {
                        eprintln!("{problem}");
                    }
                    self.problem = Some(problem);
                }
                None => return,
            }
        }
    }

    fn evict(&mut self) {
        while self.tiles.len() > CACHED_TILES {
            let oldest = self
                .tiles
                .iter()
                .filter(|(id, entry)| id.level > 0 && entry.last_used < self.frame_number)
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(id, _)| *id);
            match oldest {
                Some(id) => self.tiles.remove(&id),
                None => break,
            };
        }
        while self.heights.len() > CACHED_HEIGHTS {
            let oldest = self
                .heights
                .iter()
                .min_by_key(|(_, h)| h.0)
                .map(|(id, _)| *id);
            if let Some(id) = oldest {
                self.heights.remove(&id);
            }
        }
    }

    fn best_heights(&self, latitude: f64, longitude: f64) -> Option<(TileId, &LoadedTile)> {
        let finest_level = self.finest_level(latitude, longitude);
        let finest = TileId::containing(finest_level, latitude, longitude);
        if let Some((_, data)) = self.heights.get(&finest) {
            return Some((finest, data));
        }
        (0..=finest_level).rev().find_map(|level| {
            let id = TileId::containing(level, latitude, longitude);
            self.tiles.get(&id).map(|entry| (id, &entry.data))
        })
    }

    fn elevation(&self, latitude: f64, longitude: f64) -> Option<f64> {
        let (id, data) = self.best_heights(latitude, longitude)?;
        data.source_level?;
        Some(sample(id, &data.heights, latitude, longitude))
    }

    fn pick(&self, pose: &Pose, pixel: (f64, f64), sea_level: f64) -> Option<Geodetic> {
        let direction = pose.ray(pixel, self.viewport);
        let top = HIGHEST_ELEVATION_M * self.exaggeration;
        let bottom = LOWEST_ELEVATION_M * self.exaggeration;
        let (enter, exit) = intersect_ellipsoid(pose.eye, direction, top)?;
        let start = enter.max(0.0);
        let end = match intersect_ellipsoid(pose.eye, direction, bottom) {
            Some((hit, _)) if hit > start => hit,
            _ => exit,
        };
        let at = |t: f64| Geodetic::from_ecef(pose.eye + direction * t);
        let is_below = |t: f64| {
            let point = at(t);
            let ground = self
                .elevation(point.latitude_deg, point.longitude_deg)
                .unwrap_or(0.0);
            point.height_m <= (ground * self.exaggeration).max(sea_level)
        };
        let step = (end - start) / PICK_STEPS as f64;
        let hit = (1..=PICK_STEPS)
            .map(|index| start + step * index as f64)
            .find(|t| is_below(*t))?;
        let (mut above, mut below) = (hit - step, hit);
        for _ in 0..24 {
            let middle = (above + below) / 2.0;
            if is_below(middle) {
                below = middle;
            } else {
                above = middle;
            }
        }
        Some(at(below))
    }
}

fn sample(id: TileId, heights: &Arc<Heightfield>, latitude: f64, longitude: f64) -> f64 {
    let (column, row) = id.bounds().fractions(latitude, longitude);
    heights.sample(column, row)
}

fn clock_drift_tolerance(pose: &Pose) -> f64 {
    if pose.geodetic.height_m < LOW_ORBIT_TOP_M {
        1.0e-3
    } else {
        pose.eye.length() * EARTH_ROTATION_PER_FRAME
    }
}

fn smoothstep(start: f64, end: f64, value: f64) -> f64 {
    let t = ((value - start) / (end - start)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn orbit_lines(system: &SolarSystem, pose: &Pose) -> Vec<LineVertex> {
    let distance = |body: Body| system.position(body).distance(pose.eye);
    let nearest_in_radii = Body::ALL
        .into_iter()
        .filter(|body| *body != Body::Sun)
        .map(|body| distance(body) / body.mean_radius_m())
        .fold(f64::INFINITY, f64::min);
    let sun_in_radii = distance(Body::Sun) / Body::Sun.mean_radius_m();
    let planets_fade =
        smoothstep(200.0, 1500.0, nearest_in_radii) * smoothstep(5.0, 40.0, sun_in_radii);
    let moon_fade = smoothstep(4.0e7, 2.0e8, distance(Body::Earth))
        * (1.0 - smoothstep(1.0e10, 4.0e10, distance(Body::Earth)))
        * smoothstep(3.0e7, 1.5e8, distance(Body::Moon));
    system
        .orbits
        .iter()
        .map(|(body, points)| {
            let fade = if *body == Body::Moon {
                moon_fade
            } else {
                planets_fade
            };
            (*body, points, fade)
        })
        .filter(|(_, _, fade)| *fade > 0.01)
        .flat_map(|(body, points, fade)| {
            let color = body_style::color(body)
                .extend((fade * 0.4) as f32)
                .to_array();
            points.windows(2).flat_map(move |pair| {
                [pair[0], pair[1]].map(|point| LineVertex {
                    position: (point - pose.eye).as_vec3(),
                    color,
                })
            })
        })
        .collect()
}

fn body_instances(
    system: &SolarSystem,
    pose: &Pose,
    targets: &[Target],
    pixels_per_radian: f64,
) -> (Vec<BodyInstance>, Vec<BodyInstance>) {
    let sun = system.position(Body::Sun);
    let mut ordered = system.bodies.to_vec();
    ordered.sort_by(|a, b| b.1.distance(pose.eye).total_cmp(&a.1.distance(pose.eye)));
    let mut solids = Vec::new();
    let mut overlays = Vec::new();
    for (body, position) in ordered {
        let radius = body.mean_radius_m();
        let distance = position.distance(pose.eye).max(radius * 1.001);
        let metres_per_pixel = distance / pixels_per_radian;
        let solid = BodyInstance {
            center: (position - pose.eye).as_vec3(),
            radius: radius as f32,
            color: body_style::color(body),
            half_extent: (radius * 1.02 / (1.0 - (radius / distance).powi(2)).sqrt()) as f32,
            light_direction: (sun - position).normalize_or_zero().as_vec3(),
            kind: if body == Body::Sun {
                KIND_EMISSIVE
            } else {
                KIND_LIT
            },
            axis: Vec3::Z,
            inner_fraction: if body == Body::Moon {
                MOON_FILL
            } else {
                BODY_FILL
            },
        };
        if body == Body::Sun {
            let extent = (radius * GLOW_RADII).max(metres_per_pixel * MIN_GLOW_PIXELS);
            overlays.push(BodyInstance {
                center: solid.center * GLOW_DEPTH_SCALE,
                half_extent: extent as f32 * GLOW_DEPTH_SCALE,
                kind: KIND_GLOW,
                inner_fraction: (radius / extent) as f32,
                ..solid
            });
        }
        if radius / metres_per_pixel < MARKER_BELOW_PIXELS {
            if !targets.iter().any(|target| target.body == body) {
                continue;
            }
            let labelled = targets.iter().any(|t| t.body == body && t.label.is_some());
            let pixels = if labelled { MARKER_PIXELS } else { DOT_PIXELS };
            overlays.push(BodyInstance {
                half_extent: (metres_per_pixel * pixels) as f32,
                kind: KIND_MARKER,
                ..solid
            });
            continue;
        }
        if body != Body::Earth {
            solids.push(solid);
        }
        if body == Body::Saturn {
            overlays.push(BodyInstance {
                radius: SATURN_RING_OUTER_M as f32,
                half_extent: SATURN_RING_OUTER_M as f32,
                kind: KIND_RING,
                axis: system.saturn_pole.as_vec3(),
                inner_fraction: (radius / SATURN_RING_OUTER_M) as f32,
                ..solid
            });
        }
    }
    (solids, overlays)
}

fn hidden_behind_nearer_body(system: &SolarSystem, eye: DVec3, body: Body) -> bool {
    let target = system.position(body) - eye;
    system.bodies.iter().any(|(other, position)| {
        let offset = position - eye;
        *other != body
            && offset.length() < target.length()
            && target.angle_between(offset)
                < (other.mean_radius_m() / offset.length()).min(1.0).asin()
    })
}

fn find_targets(
    system: &SolarSystem,
    pose: &Pose,
    focused: Body,
    (width, height): (f64, f64),
    text_scale: f64,
) -> Vec<Target> {
    let focal = height / (2.0 * (VERTICAL_FOV / 2.0).tan());
    let size = LABEL_SIZE * text_scale;
    let mut ordered = system.bodies.to_vec();
    ordered.sort_by_key(|(body, _)| match body {
        _ if *body == focused => 0,
        Body::Sun => 1,
        Body::Earth => 2,
        Body::Jupiter | Body::Saturn | Body::Uranus | Body::Neptune => 3,
        Body::Moon => 5,
        _ => 4,
    });
    let status_area = Rect {
        left: 0.0,
        top: 0.0,
        right: STATUS_WIDTH * text_scale,
        bottom: STATUS_HEIGHT * text_scale,
    };
    let mut occupied = vec![status_area];
    let mut targets = Vec::new();
    for (body, position) in ordered {
        let offset = position - pose.eye;
        let depth = offset.dot(pose.forward);
        if depth <= 0.0 || hidden_behind_nearer_body(system, pose.eye, body) {
            continue;
        }
        let x = width / 2.0 + offset.dot(pose.right) / depth * focal;
        let y = height / 2.0 - offset.dot(pose.up) / depth * focal;
        let radius = body.mean_radius_m() / depth * focal;
        if !(-radius..width + radius).contains(&x) || !(-radius..height + radius).contains(&y) {
            continue;
        }
        let marker = radius.max(MARKER_PIXELS);
        let label_width = body_style::name(body).chars().count() as f64 * size * 0.55;
        let label = Rect {
            left: x + marker + 5.0,
            top: y - size * 0.6,
            right: x + marker + 5.0 + label_width,
            bottom: y + size * 0.6,
        };
        let marker_area = Rect {
            left: x - marker,
            top: y - marker,
            right: x + marker,
            bottom: y + marker,
        };
        let free = occupied
            .iter()
            .all(|other| !other.overlaps(&label) && !other.overlaps(&marker_area));
        let wanted = radius < LABEL_UNTIL_PIXELS && free;
        if wanted {
            occupied.extend([label, marker_area]);
        }
        targets.push(Target {
            body,
            x,
            y,
            radius: marker,
            label: wanted.then_some(label),
        });
    }
    targets
}

#[cfg(test)]
mod tests {
    use earth_core::time::{CivilTime, Instant};

    use super::*;

    fn system() -> SolarSystem {
        let when = CivilTime {
            year: 2026,
            month: 12,
            day: 24,
            hour: 12,
            minute: 0,
        };
        SolarSystem::at(Instant::from_civil(when), 0)
    }

    #[test]
    fn labels_never_overlap() {
        let system = system();
        let mut camera = Camera::new(0.0, 0.0, 2.0e7, 0.0, 0.0);
        camera.fly_to_system(&system);
        for step in 0..300 {
            camera.update(0.02, 0.0, 0.0, Motion::default());
            let pose = camera.pose(&system, |_, _| 0.0);
            let targets = find_targets(&system, &pose, camera.body(), (1280.0, 800.0), 1.0);
            let labels: Vec<Rect> = targets.iter().filter_map(|t| t.label).collect();
            for (index, label) in labels.iter().enumerate() {
                assert!(
                    labels[index + 1..].iter().all(|l| !l.overlaps(label)),
                    "{step}"
                );
            }
        }
    }

    #[test]
    fn bodies_behind_a_nearer_body_are_hidden() {
        let system = system();
        let toward_moon = system.position(Body::Moon).normalize();
        assert!(hidden_behind_nearer_body(
            &system,
            toward_moon * -2.0e7,
            Body::Moon
        ));
        assert!(!hidden_behind_nearer_body(
            &system,
            toward_moon * 2.0e7,
            Body::Moon
        ));
    }
}
