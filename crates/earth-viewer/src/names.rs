use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;

use earth_core::data_file::DataError;
use earth_core::geodesy::Geodetic;
use earth_core::landmarks::LandmarkKind;
use earth_core::places::{PlaceStore, WorldPlace, WorldPlaceKind};
use earth_core::tile::TileId;
use earth_core::vector_tiles::LongitudeLatitude;
use glam::DVec3;

const FARTHEST_PLACE_M: f64 = 4.0e7;
const REACH_PER_RANK: f64 = 0.55;
const LOCAL_NAMES_SEEN_BELOW_M: f64 = 100_000.0;
const LOCAL_MARGIN_M: f64 = 60_000.0;

type Cell = (u32, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NameStyle {
    Area,
    Water,
    City,
    Local,
    Street,
    Landmark(LandmarkKind),
}

#[derive(Clone, Debug)]
pub struct NamedPoint {
    pub text: String,
    pub latitude: f64,
    pub longitude: f64,
    pub position: DVec3,
    pub up: DVec3,
    pub priority: u32,
    pub nearest_m: f64,
    pub reach_m: f64,
    pub style: NameStyle,
}

pub struct WorldNames {
    pub attribution: Option<String>,
    pub problem: Option<String>,
    points: Vec<NamedPoint>,
    incoming: Receiver<Result<Vec<WorldPlace>, DataError>>,
    is_loading: bool,
    local: LocalNames,
}

struct LocalNames {
    level: Option<u8>,
    requests: Sender<Cell>,
    found: Receiver<Result<Vec<NamedPoint>, DataError>>,
    asked: Option<Cell>,
    is_waiting: bool,
    points: Vec<NamedPoint>,
}

impl NamedPoint {
    pub fn new(
        text: &str,
        [longitude, latitude]: LongitudeLatitude,
        priority: u32,
        reach_m: f64,
        style: NameStyle,
    ) -> Self {
        let point = Geodetic::new(latitude, longitude, 0.0);
        Self {
            text: text.to_owned(),
            latitude,
            longitude,
            position: point.to_ecef(),
            up: point.up(),
            priority,
            nearest_m: 0.0,
            reach_m,
            style,
        }
    }

    pub fn is_visible_from(&self, eye: DVec3) -> bool {
        let offset = eye - self.position;
        let distance_squared = offset.length_squared();
        distance_squared <= self.reach_m * self.reach_m
            && distance_squared >= self.nearest_m * self.nearest_m
            && offset.dot(self.up) > 0.0
    }
}

impl WorldNames {
    pub fn start(folder: &Path) -> Result<Self, DataError> {
        let store = PlaceStore::open(folder)?;
        let attribution = store
            .metadata()
            .map(|metadata| metadata.attribution.clone());
        let levels = store
            .metadata()
            .map_or_else(Vec::new, |metadata| metadata.levels.clone());
        let local_level = store.metadata().and_then(|metadata| metadata.local_level);
        let store = Arc::new(store);
        let local = LocalNames::start(store.clone(), local_level);
        let (sender, incoming) = channel();
        thread::spawn(move || {
            for level in levels {
                if sender.send(store.load_level(level)).is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            local,
            attribution,
            problem: None,
            points: Vec::new(),
            incoming,
            is_loading: true,
        })
    }

    pub fn receive(&mut self, eye: Option<Geodetic>) {
        if let Err(problem) = self.local.follow(eye) {
            self.problem = Some(problem.to_string());
        }
        while self.is_loading {
            match self.incoming.try_recv() {
                Ok(Ok(places)) => {
                    self.points.extend(places.iter().map(world_name));
                    self.points.sort_by_key(|point| point.priority);
                }
                Ok(Err(problem)) => self.problem = Some(problem.to_string()),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.is_loading = false,
            }
        }
    }

    pub fn is_loading(&self) -> bool {
        self.is_loading || self.local.is_waiting
    }

    pub fn local(&self) -> &[NamedPoint] {
        &self.local.points
    }

    pub fn points(&self) -> &[NamedPoint] {
        &self.points
    }
}

impl LocalNames {
    fn start(store: Arc<PlaceStore>, level: Option<u8>) -> Self {
        let (requests, asked) = channel::<Cell>();
        let (sender, found) = channel();
        if let Some(level) = level {
            thread::spawn(move || {
                while let Ok(mut cell) = asked.recv() {
                    while let Ok(newer) = asked.try_recv() {
                        cell = newer;
                    }
                    if sender.send(names_around(&store, level, cell)).is_err() {
                        return;
                    }
                }
            });
        }
        Self {
            level,
            requests,
            found,
            asked: None,
            is_waiting: false,
            points: Vec::new(),
        }
    }

    fn follow(&mut self, eye: Option<Geodetic>) -> Result<(), DataError> {
        let cell = self
            .level
            .zip(eye.filter(|eye| eye.height_m < LOCAL_NAMES_SEEN_BELOW_M))
            .map(|(level, eye)| {
                let tile = TileId::containing(level, eye.latitude_deg, eye.longitude_deg);
                (tile.x, tile.y)
            });
        if let Some(cell) = cell
            && self.asked != Some(cell)
            && self.requests.send(cell).is_ok()
        {
            self.asked = Some(cell);
            self.is_waiting = true;
        }
        if let Ok(found) = self.found.try_recv() {
            self.is_waiting = false;
            self.points = found?;
        }
        Ok(())
    }
}

fn names_around(store: &PlaceStore, level: u8, (x, y): Cell) -> Result<Vec<NamedPoint>, DataError> {
    let centre = TileId::new(level, x, y);
    let bounds = centre.bounds();
    let middle =
        Geodetic::new(bounds.latitude(0.5), bounds.west + bounds.size / 2.0, 0.0).to_ecef();
    let mut points = Vec::new();
    let around = (-1..=1).flat_map(|south| (-1..=1).map(move |east| (east, south)));
    for tile in around.filter_map(|(east, south)| centre.neighbor(east, south)) {
        let places = store.load_tile(tile)?;
        points.extend(
            places
                .iter()
                .map(world_name)
                .filter(|point| point.position.distance(middle) < point.reach_m + LOCAL_MARGIN_M),
        );
    }
    Ok(points)
}

fn world_name(place: &WorldPlace) -> NamedPoint {
    let (style, nearest_m) = match place.kind {
        WorldPlaceKind::Continent => (NameStyle::Area, 5.0e6),
        WorldPlaceKind::Country | WorldPlaceKind::Territory => (NameStyle::Area, 4.0e5),
        WorldPlaceKind::State => (NameStyle::Area, 1.5e5),
        WorldPlaceKind::Ocean => (NameStyle::Water, 1.0e6),
        WorldPlaceKind::Sea
        | WorldPlaceKind::Gulf
        | WorldPlaceKind::Bay
        | WorldPlaceKind::Strait
        | WorldPlaceKind::Lagoon
        | WorldPlaceKind::Fjord => (NameStyle::Water, 0.0),
        WorldPlaceKind::City | WorldPlaceKind::Town | WorldPlaceKind::Village => {
            (NameStyle::City, 0.0)
        }
        WorldPlaceKind::Neighbourhood
        | WorldPlaceKind::Peak
        | WorldPlaceKind::Island
        | WorldPlaceKind::Park
        | WorldPlaceKind::Airport
        | WorldPlaceKind::Other => (NameStyle::Local, 0.0),
    };
    let reach_m = FARTHEST_PLACE_M * REACH_PER_RANK.powi(place.rank as i32);
    NamedPoint {
        nearest_m,
        ..NamedPoint::new(&place.name, place.point, place.rank, reach_m, style)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recife() -> NamedPoint {
        world_name(&WorldPlace {
            name: "Recife".to_owned(),
            kind: WorldPlaceKind::City,
            rank: 5,
            point: [-34.88, -8.05],
        })
    }

    #[test]
    fn names_appear_by_distance_and_never_through_the_planet() {
        let above =
            |latitude, longitude, height| Geodetic::new(latitude, longitude, height).to_ecef();
        assert!(recife().is_visible_from(above(-8.05, -34.88, 300.0)));
        assert!(recife().is_visible_from(above(-8.05, -34.88, 1.0e6)));
        assert!(!recife().is_visible_from(above(-8.05, -34.88, 2.0e7)));
        assert!(!recife().is_visible_from(above(8.05, 145.12, 300.0)));
    }

    #[test]
    fn country_names_leave_when_the_camera_is_close() {
        let brazil = world_name(&WorldPlace {
            name: "Brasil".to_owned(),
            kind: WorldPlaceKind::Country,
            rank: 1,
            point: [-50.0, -12.0],
        });
        assert!(!brazil.is_visible_from(Geodetic::new(-12.0, -50.0, 1.0e4).to_ecef()));
        assert!(brazil.is_visible_from(Geodetic::new(-12.0, -50.0, 5.0e6).to_ecef()));
    }
}
