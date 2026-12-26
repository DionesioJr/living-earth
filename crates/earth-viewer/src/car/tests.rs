use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use earth_core::collision::{Sheet, Shown, World};
use earth_core::driving::{Car, Controls, Spot, StreetIndex, WHEELBASE_M};
use earth_core::terrain::{Heightfield, TerrainStore};
use earth_core::tile::TileId;
use earth_core::vector_tiles::{LongitudeLatitude, Street, StreetStore};
use earth_core::water_layer::WaterAtlas;
use glam::DVec2;

use super::{Streetscape, WaterMap};
use crate::camera::SolidSource;
use crate::loader::TerrainFolders;

const AVENUE: &str = "Avenida Boa Viagem";
const START: (f64, f64) = (-8.1330, -34.8995);
const ROUTE_M: f64 = 2_000.0;
const LEVEL: u8 = 14;
const FRAME_S: f64 = 1.0 / 60.0;
const CRUISE_M_S: f64 = 13.0;
const METRES_PER_DEGREE_NORTH: f64 = 110_574.0;
const METRES_PER_DEGREE_EAST: f64 = 111_320.0;

struct Terrain {
    store: TerrainStore,
    tiles: RefCell<HashMap<TileId, Arc<Heightfield>>>,
}

impl Terrain {
    fn height(&self, latitude: f64, longitude: f64) -> f64 {
        let level = self
            .store
            .catalog()
            .finest_level(latitude, longitude)
            .unwrap_or(0);
        let tile = TileId::containing(level, latitude, longitude);
        let heights = self
            .tiles
            .borrow_mut()
            .entry(tile)
            .or_insert_with(|| self.store.load(tile).heightfield)
            .clone();
        let (column, row) = tile.bounds().fractions(latitude, longitude);
        heights.sample(column, row)
    }
}

fn flat([longitude, latitude]: LongitudeLatitude) -> DVec2 {
    DVec2::new(
        (longitude - START.1) * METRES_PER_DEGREE_EAST * START.0.to_radians().cos(),
        (latitude - START.0) * METRES_PER_DEGREE_NORTH,
    )
}

fn geographic(point: DVec2) -> (f64, f64) {
    (
        START.0 + point.y / METRES_PER_DEGREE_NORTH,
        START.1 + point.x / (METRES_PER_DEGREE_EAST * START.0.to_radians().cos()),
    )
}

fn around(latitude: f64, longitude: f64) -> impl Iterator<Item = TileId> {
    let middle = TileId::containing(LEVEL, latitude, longitude);
    (-1..=1).flat_map(move |south| (-1..=1).filter_map(move |east| middle.neighbor(east, south)))
}

fn route(streets: &[Street]) -> Vec<DVec2> {
    let pieces: Vec<Vec<DVec2>> = streets
        .iter()
        .filter(|street| street.name.as_deref() == Some(AVENUE))
        .map(|street| street.points.iter().copied().map(flat).collect())
        .collect();
    let first = pieces
        .iter()
        .min_by(|a, b| a[0].length().total_cmp(&b[0].length()))
        .expect("the avenue is in the data");
    let mut route = first.clone();
    let mut travelled = 0.0;
    while travelled < ROUTE_M + 60.0 {
        let end = route[route.len() - 1];
        let ahead = (end - route[route.len() - 2]).normalize();
        let next = pieces
            .iter()
            .filter_map(|piece| {
                let from = piece.iter().position(|point| {
                    point.distance(end) < 25.0 && (*point - end).dot(ahead) >= -0.5
                })?;
                let rest: Vec<DVec2> = piece[from..]
                    .iter()
                    .copied()
                    .filter(|point| (*point - end).dot(ahead) > 0.5)
                    .collect();
                let turns = (*rest.first()? - end).normalize().dot(ahead);
                (turns > 0.8).then_some((rest, turns))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((rest, _)) = next else {
            break;
        };
        for point in rest {
            travelled += point.distance(route[route.len() - 1]);
            route.push(point);
        }
    }
    route
}

fn along(route: &[DVec2], metres: f64) -> DVec2 {
    let mut left = metres;
    for pair in route.windows(2) {
        let length = pair[0].distance(pair[1]);
        if left <= length {
            return pair[0].lerp(pair[1], left / length.max(1.0e-9));
        }
        left -= length;
    }
    route[route.len() - 1]
}

fn progress(route: &[DVec2], point: DVec2, from: f64) -> f64 {
    (0..80)
        .map(|step| from + f64::from(step) * 0.25)
        .min_by(|a, b| {
            along(route, *a)
                .distance(point)
                .total_cmp(&along(route, *b).distance(point))
        })
        .unwrap_or(from)
}

#[test]
#[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
fn drives_two_kilometres_of_boa_viagem_by_itself() {
    let data = std::env::var_os("EARTH_DATA").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        PathBuf::from,
    );
    let regions = data.join("regions");
    let folders = TerrainFolders {
        global: data.join("terrain"),
        regions: regions.clone(),
    };
    let terrain = Terrain {
        store: folders.open().unwrap(),
        tiles: RefCell::default(),
    };
    let street_store = StreetStore::open(&crate::streets::regions_folder(&regions)).unwrap();
    let mut streets = Vec::new();
    for step in 0..6 {
        for tile in around(
            START.0 + f64::from(step) * 0.006,
            START.1 + f64::from(step) * 0.001,
        ) {
            streets.extend(street_store.load(tile).unwrap().streets);
        }
    }
    let route = route(&streets);
    let index = StreetIndex::new(START.0, START.1, &streets);
    let water_atlas =
        WaterAtlas::open(&data.join("rivers"), &data.join("water"), &regions).unwrap();
    let water_map = WaterMap::default();
    let details = crate::city_details::regions_folder(&regions);
    let solids = SolidSource::open(&regions, &details).unwrap();
    let mut sheets: HashMap<TileId, Arc<Sheet>> = HashMap::new();
    let height = |latitude, longitude| terrain.height(latitude, longitude);
    let water = |latitude, longitude| water_map.is_water(&water_atlas, latitude, longitude);

    let start = along(&route, 0.0);
    let heading = (along(&route, 8.0) - start).normalize();
    let (latitude, longitude) = geographic(start);
    let spot: Spot = index.spots(
        latitude,
        longitude,
        heading.x.atan2(heading.y).to_degrees(),
        30.0,
    )[0];
    let mut place = (spot.latitude, spot.longitude);
    let mut car: Option<Car> = None;
    let (mut travelled, mut driven, mut frames) = (0.0, 0.0, 0);
    let (mut jump, mut tilt, mut fastest, mut widest) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let (mut steepest, mut climbing) = (0.0_f64, 0.0_f64);
    while driven < ROUTE_M && frames < 60 * 600 {
        frames += 1;
        for tile in around(place.0, place.1) {
            sheets.entry(tile).or_insert_with(|| {
                let ground = |latitude, longitude| terrain.height(latitude, longitude);
                Arc::new(solids.sheet(tile, &ground).unwrap())
            });
        }
        let near: Vec<Arc<Sheet>> = around(place.0, place.1)
            .map(|tile| sheets[&tile].clone())
            .collect();
        let world = World::new(place.0, place.1, near, Shown::ALL, 1.0);
        let road = Streetscape {
            world: &world,
            streets: &index,
            road_height: &height,
            is_water: &water,
        };
        let at = world.local(place.0, place.1, 0.0).truncate();
        let mut current =
            car.unwrap_or_else(|| Car::parked(at, spot.heading_deg.to_radians(), &road));
        current.at = at;
        let here = flat([place.1, place.0]);
        travelled = progress(&route, here, travelled);
        let ahead = 7.0 + current.speed * 0.5;
        let (from, to) = (along(&route, travelled), along(&route, travelled + ahead));
        let tangent = (to - from).normalize_or(heading);
        let right = DVec2::new(tangent.y, -tangent.x);
        widest = widest.max((here - from).dot(right).abs());
        let aim = to - here;
        let bearing = aim.x.atan2(aim.y) - current.heading;
        let wanted = (2.0 * WHEELBASE_M * bearing.sin() / aim.length()).atan();
        let limit = (6.4 * WHEELBASE_M / current.speed.powi(2).max(1.0e-6))
            .atan()
            .min(0.553);
        let controls = Controls {
            accelerate: current.speed < CRUISE_M_S,
            steer: (wanted / limit).clamp(-1.0, 1.0),
            ..Controls::default()
        };
        let before = current;
        current.step(FRAME_S, controls, &road);
        place = world.geographic(current.at);
        driven += current.at.distance(before.at);
        let rise = current.height - before.height;
        if frames > 1 {
            steepest = steepest.max(rise.abs());
            jump = jump.max((rise - climbing).abs());
        }
        climbing = rise;
        tilt = tilt
            .max(current.body_pitch().to_degrees().abs())
            .max(current.body_roll().to_degrees().abs());
        fastest = fastest.max(current.speed_km_h());
        car = Some(current);
    }
    let car = car.expect("the car was placed");
    println!(
        "distância {driven:.0} m em {:.0} s, maior velocidade {fastest:.0} km/h, maior subida {:.1} mm por quadro, maior salto (mudança da subida entre quadros) {:.1} mm, maior inclinação {tilt:.2} graus, colisões {}, maior afastamento do eixo da via {widest:.1} m",
        f64::from(frames) * FRAME_S,
        steepest * 1000.0,
        jump * 1000.0,
        car.hits,
    );
    assert!(driven >= ROUTE_M, "{driven}");
    assert!(jump < 0.02, "{jump}");
    assert!(tilt < 20.0, "{tilt}");
}
