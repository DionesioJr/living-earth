use std::collections::HashMap;
use std::path::Path;

use earth_core::buildings::BuildingStore;
use earth_core::geodesy::SEMI_MAJOR_AXIS_M;
use earth_core::soundscape::Scene;
use earth_core::tile::{TILE_CELLS, TILE_SAMPLES, TileId};
use earth_core::vegetation::{VegetationDetail, VegetationStore};
use earth_core::water::{WaterClass, WaterMask, WaterStore};
use earth_core::weather::{Weather, WeatherField};

use super::Listener;

const WATER_LEVEL: u8 = 12;
const BUILDING_LEVEL: u8 = 14;
const TREE_RADIUS_M: f64 = 120.0;
const BUILDING_RADIUS_M: f64 = 200.0;
const DENSE_BUILT_SHARE: f64 = 0.35;
const NEAR_GROUND_M: f64 = 1_000.0;
const CACHED_TILES: usize = 48;
const METRES_PER_DEGREE: f64 = SEMI_MAJOR_AXIS_M * std::f64::consts::PI / 180.0;

#[derive(Clone, Copy)]
struct Patch {
    east_m: f64,
    north_m: f64,
    area_m2: f64,
}

#[derive(Default)]
struct Surroundings {
    sea_distance_m: Option<f64>,
    water_distance_m: Option<f64>,
    is_over_land: bool,
    tree_cover: f64,
    building_density: f64,
}

pub struct Sensor {
    weather: Option<Weather>,
    water: Option<WaterStore>,
    vegetation: Option<VegetationStore>,
    buildings: Option<BuildingStore>,
    masks: HashMap<TileId, Option<WaterMask>>,
    trees: HashMap<TileId, Vec<Spot>>,
    footprints: HashMap<TileId, Vec<Spot>>,
}

#[derive(Clone, Copy)]
struct Spot {
    latitude: f64,
    longitude: f64,
    area_m2: f64,
}

fn reported<T>(what: &str, opened: Result<T, impl std::fmt::Display>) -> Option<T> {
    opened
        .map_err(|error| eprintln!("Som ambiente sem {what}: {error}"))
        .ok()
}

impl Sensor {
    pub fn open(data: &Path, regions: &Path) -> Self {
        let weather = data.join("weather/current");
        Self {
            weather: weather
                .join("metadata.json")
                .is_file()
                .then(|| reported("previsão do tempo", Weather::open(&weather)))
                .flatten(),
            water: reported("água", WaterStore::open(&data.join("water"), regions)),
            vegetation: reported("árvores", VegetationStore::open(regions)),
            buildings: reported("prédios", BuildingStore::open(regions)),
            masks: HashMap::new(),
            trees: HashMap::new(),
            footprints: HashMap::new(),
        }
    }

    pub fn scene(&mut self, listener: Listener) -> Scene {
        let (latitude, longitude) = (listener.latitude_deg, listener.longitude_deg);
        let around = if listener.height_above_ground_m < NEAR_GROUND_M * 3.0 {
            self.surroundings(latitude, longitude)
        } else {
            Surroundings::default()
        };
        let weather = self.weather.as_ref();
        Scene {
            latitude_deg: latitude,
            longitude_deg: longitude,
            altitude_m: listener.altitude_m,
            height_above_ground_m: listener.height_above_ground_m,
            is_underwater: listener.is_underwater,
            sun_elevation_deg: listener.sun_elevation_deg,
            sea_distance_m: around.sea_distance_m,
            water_distance_m: around.water_distance_m,
            is_over_land: around.is_over_land,
            wind_m_s: weather
                .and_then(|weather| weather.wind(latitude, longitude))
                .map(|wind| wind.speed_m_s()),
            precipitation_mm_h: weather.and_then(|weather| {
                weather.sample(WeatherField::PrecipitationRate, latitude, longitude)
            }),
            tree_cover: around.tree_cover,
            building_density: around.building_density,
        }
    }

    fn surroundings(&mut self, latitude: f64, longitude: f64) -> Surroundings {
        if self.trees.len() + self.footprints.len() + self.masks.len() > CACHED_TILES {
            self.trees.clear();
            self.footprints.clear();
            self.masks.clear();
        }
        let mut around = Surroundings::default();
        self.sense_water(latitude, longitude, &mut around);
        let trees = self.tree_patches(latitude, longitude);
        around.tree_cover = share(&trees, TREE_RADIUS_M);
        let footprints = self.building_patches(latitude, longitude);
        around.building_density =
            (share(&footprints, BUILDING_RADIUS_M) / DENSE_BUILT_SHARE).min(1.0);
        around.is_over_land |= around.tree_cover > 0.0 || around.building_density > 0.0;
        around
    }

    fn sense_water(&mut self, latitude: f64, longitude: f64, around: &mut Surroundings) {
        let Some(store) = &self.water else {
            return;
        };
        let middle = TileId::containing(WATER_LEVEL, latitude, longitude);
        let east_scale = METRES_PER_DEGREE * latitude.to_radians().cos();
        for (east, south) in (-1..=1).flat_map(|south| (-1..=1).map(move |east| (east, south))) {
            let Some(tile) = middle.neighbor(east, south) else {
                continue;
            };
            let mask = self.masks.entry(tile).or_insert_with(|| {
                reported("água", store.load(tile))
                    .flatten()
                    .map(|loaded| loaded.mask)
            });
            let Some(mask) = mask else {
                continue;
            };
            let bounds = tile.bounds();
            if (east, south) == (0, 0) {
                let (column, row) = bounds.fractions(latitude, longitude);
                around.is_over_land = mask.nearest(column, row) == WaterClass::Land;
            }
            for (index, class) in mask.classes().iter().enumerate() {
                let found = match class {
                    WaterClass::Ocean => &mut around.sea_distance_m,
                    WaterClass::River | WaterClass::Lake => &mut around.water_distance_m,
                    WaterClass::Land | WaterClass::Unknown => continue,
                };
                let column = (index % TILE_SAMPLES) as f64 / TILE_CELLS as f64;
                let row = (index / TILE_SAMPLES) as f64 / TILE_CELLS as f64;
                let north_m = (bounds.latitude(row) - latitude) * METRES_PER_DEGREE;
                let east_m = (bounds.longitude(column) - longitude) * east_scale;
                let distance = north_m.hypot(east_m);
                if found.is_none_or(|nearest| distance < nearest) {
                    *found = Some(distance);
                }
            }
        }
    }

    fn tree_patches(&mut self, latitude: f64, longitude: f64) -> Vec<Patch> {
        let Some(store) = &self.vegetation else {
            return Vec::new();
        };
        let Some(level) = store.metadata().map(|layer| layer.level).max() else {
            return Vec::new();
        };
        let cells = store
            .metadata()
            .map(|layer| layer.tile_cells)
            .max()
            .unwrap_or(TILE_CELLS) as f64;
        gather(
            &mut self.trees,
            level,
            latitude,
            longitude,
            TREE_RADIUS_M,
            |tile| {
                if !store.covers(tile) {
                    return Vec::new();
                }
                let Some(grid) = reported("árvores", store.load(tile)).flatten() else {
                    return Vec::new();
                };
                let detail = VegetationDetail {
                    block_cells: 1,
                    widening: 1.0,
                    narrowest_crown_m: 4.0,
                    widest_crown_m: 16.0,
                };
                let bounds = tile.bounds();
                grid.plant(tile, detail)
                    .iter()
                    .map(|tree| Spot {
                        latitude: bounds.latitude(tree.row / cells),
                        longitude: bounds.longitude(tree.column / cells),
                        area_m2: std::f64::consts::PI * tree.crown_radius_m.powi(2),
                    })
                    .collect()
            },
        )
    }

    fn building_patches(&mut self, latitude: f64, longitude: f64) -> Vec<Patch> {
        let Some(store) = &self.buildings else {
            return Vec::new();
        };
        gather(
            &mut self.footprints,
            BUILDING_LEVEL,
            latitude,
            longitude,
            BUILDING_RADIUS_M,
            |tile| {
                if !store.covers(tile) {
                    return Vec::new();
                }
                let Some(content) = reported("prédios", store.load(tile)) else {
                    return Vec::new();
                };
                content
                    .buildings
                    .iter()
                    .filter_map(|building| footprint(building.rings.first()?))
                    .collect()
            },
        )
    }
}

fn footprint(ring: &[[f64; 2]]) -> Option<Spot> {
    let &[longitude, latitude] = ring.first()?;
    let east_scale = METRES_PER_DEGREE * latitude.to_radians().cos();
    let metres = |point: &[f64; 2]| {
        (
            (point[0] - longitude) * east_scale,
            (point[1] - latitude) * METRES_PER_DEGREE,
        )
    };
    let doubled: f64 = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(from, to)| {
            let ((x0, y0), (x1, y1)) = (metres(from), metres(to));
            x0 * y1 - x1 * y0
        })
        .sum();
    Some(Spot {
        latitude,
        longitude,
        area_m2: doubled.abs() / 2.0,
    })
}

fn gather(
    cache: &mut HashMap<TileId, Vec<Spot>>,
    level: u8,
    latitude: f64,
    longitude: f64,
    radius_m: f64,
    load: impl Fn(TileId) -> Vec<Spot>,
) -> Vec<Patch> {
    let east_scale = METRES_PER_DEGREE * latitude.to_radians().cos();
    let north_reach = radius_m / METRES_PER_DEGREE;
    let east_reach = radius_m / east_scale.max(1.0);
    let mut tiles: Vec<TileId> = [-1.0, 1.0]
        .iter()
        .flat_map(|north| [-1.0, 1.0].map(move |east| (*north, east)))
        .map(|(north, east)| {
            TileId::containing(
                level,
                latitude + north * north_reach,
                longitude + east * east_reach,
            )
        })
        .collect();
    tiles.sort_unstable();
    tiles.dedup();
    let mut patches = Vec::new();
    for tile in tiles {
        let spots = cache.entry(tile).or_insert_with(|| load(tile));
        patches.extend(
            spots
                .iter()
                .map(|spot| Patch {
                    east_m: (spot.longitude - longitude) * east_scale,
                    north_m: (spot.latitude - latitude) * METRES_PER_DEGREE,
                    area_m2: spot.area_m2,
                })
                .filter(|patch| patch.east_m.hypot(patch.north_m) <= radius_m),
        );
    }
    patches
}

fn share(patches: &[Patch], radius_m: f64) -> f64 {
    let covered: f64 = patches.iter().map(|patch| patch.area_m2).sum();
    (covered / (std::f64::consts::PI * radius_m * radius_m)).min(1.0)
}
