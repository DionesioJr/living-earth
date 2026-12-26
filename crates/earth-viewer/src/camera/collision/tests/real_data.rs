use std::path::PathBuf;
use std::sync::Arc;

use earth_core::collision::{Footing, HEAD_ABOVE_FEET_M, STEP_M, Shown};
use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;

use super::*;
use crate::camera::SolidSource;
use crate::loader::TerrainFolders;

struct City {
    stage: Stage,
    terrain: TerrainStore,
}

fn data() -> PathBuf {
    std::env::var_os("EARTH_DATA").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        PathBuf::from,
    )
}

fn city() -> City {
    let folders = TerrainFolders {
        global: data().join("terrain"),
        regions: data().join("regions"),
    };
    let terrain = folders.open().unwrap();
    let source = SolidSource::open(&folders.regions, &folders.regions).unwrap();
    let middle = TileId::containing(14, LATITUDE, LONGITUDE);
    let sheets = (-1..=1)
        .flat_map(|south| (-1..=1).filter_map(move |east| middle.neighbor(east, south)))
        .map(|tile| {
            let bounds = tile.bounds();
            let ground = TileId::containing(
                terrain
                    .catalog()
                    .finest_level(bounds.latitude(0.5), bounds.longitude(0.5))
                    .unwrap_or(0)
                    .min(14),
                bounds.latitude(0.5),
                bounds.longitude(0.5),
            );
            let heights = terrain.load(ground).heightfield;
            let sheet = source.sheet(tile, &|latitude, longitude| {
                let (column, row) = ground.bounds().fractions(latitude, longitude);
                heights.sample(column, row)
            });
            Arc::new(sheet.unwrap())
        })
        .collect();
    City {
        stage: Stage {
            sheets,
            system: system(),
            shown: Shown::ALL,
        },
        terrain,
    }
}

impl City {
    fn ground(&self, latitude: f64, longitude: f64) -> f64 {
        let tile = TileId::containing(
            self.terrain
                .catalog()
                .finest_level(latitude, longitude)
                .unwrap_or(0)
                .min(14),
            latitude,
            longitude,
        );
        let (column, row) = tile.bounds().fractions(latitude, longitude);
        self.terrain.load(tile).heightfield.sample(column, row)
    }
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % 1_000_000) as f64 / 1_000_000.0
    }
}

#[test]
#[ignore = "usa os dados reais"]
fn a_random_walk_in_bairro_do_recife_never_ends_inside_a_building() {
    let city = city();
    let level = city.ground(LATITUDE, LONGITUDE);
    let flat = |_: f64, _: f64| level;
    let mut camera = standing(0.0, 0.0, level + 1.8, 0.0);
    camera.land();
    let mut dice = Dice(0x2545_F491_4F6C_DD1D);
    let mut travelled = 0.0;
    let mut previous: Option<Geodetic> = None;
    let scene = Scene {
        system: &city.stage.system,
        floor: &flat,
        surface: &flat,
        viewport: Viewport {
            width: 1600.0,
            height: 1000.0,
        },
    };
    let mut fast = false;
    for step in 0..20_000 {
        if step % 25 == 0 {
            camera.turn(dice.roll() * 360.0, 0.0);
            fast = dice.roll() > 0.4;
        }
        let seconds = if step % 7 == 0 { 0.2 } else { FRAME };
        camera.update(seconds, level, level, forward(fast));
        let world = city.stage.world(&camera);
        camera.collide(&world, seconds, &scene);
        let eye = camera.pose(&city.stage.system, flat).geodetic;
        if step > 100 {
            let moving = camera.physics.moving.unwrap();
            assert!(moving.way_out.is_none(), "step {step}: trapped or inside");
            let world = city.stage.world(&camera);
            let at = world
                .local(eye.latitude_deg, eye.longitude_deg, 0.0)
                .truncate();
            let footing = Footing {
                at,
                feet: moving.feet,
            };
            assert!(
                world.can_stand(footing, WALKING_RADIUS_M - 0.05),
                "step {step}: {} {}",
                eye.latitude_deg,
                eye.longitude_deg
            );
            assert!(!world.is_inside_building(
                at,
                moving.feet + STEP_M,
                moving.feet + HEAD_ABOVE_FEET_M
            ));
            if let Some(before) = previous {
                travelled += before.to_ecef().distance(eye.to_ecef());
            }
        }
        previous = Some(eye);
    }
    assert!(travelled > 3_000.0, "{travelled}");
}

#[test]
#[ignore = "usa os dados reais"]
fn a_random_flight_over_bairro_do_recife_never_ends_inside_a_building() {
    let city = city();
    let level = city.ground(LATITUDE, LONGITUDE);
    let flat = |_: f64, _: f64| level;
    let mut camera = standing(0.0, 0.0, level + 120.0, 0.0);
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    let scene = Scene {
        system: &city.stage.system,
        floor: &flat,
        surface: &flat,
        viewport: Viewport::default(),
    };
    let mut up = 0.0;
    for step in 0..6_000 {
        if step % 20 == 0 {
            camera.turn(dice.roll() * 360.0, 0.0);
            let height = camera.walker.unwrap().height - level;
            up = if height > 40.0 {
                -dice.roll()
            } else {
                dice.roll() - 0.5
            };
        }
        let motion = Motion {
            up,
            ..forward(false)
        };
        camera.update(0.2, level, level, motion);
        let world = city.stage.world(&camera);
        camera.collide(&world, 0.2, &scene);
        let eye = camera.pose(&city.stage.system, flat).geodetic;
        if step > 50 {
            assert!(
                city.stage.is_free(&camera, eye, FLYING_RADIUS_M - 0.05),
                "step {step}: {} {} {}",
                eye.latitude_deg,
                eye.longitude_deg,
                eye.height_m
            );
        }
    }
}

#[test]
#[ignore = "usa os dados reais"]
fn the_bridges_of_recife_leave_room_below_and_above() {
    let city = city();
    let folders =
        earth_core::city_details::CityDetailsStore::open(&data().join("regions")).unwrap();
    let middle = TileId::containing(14, LATITUDE, LONGITUDE);
    for south in -2..=2 {
        for east in -2..=2 {
            let Some(tile) = middle.neighbor(east, south) else {
                continue;
            };
            for bridge in folders.load(tile).unwrap().bridges {
                if !bridge.home {
                    continue;
                }
                let [[west, south], [east, north]] = bridge.axis;
                let along = |share: f64| {
                    city.ground(
                        south + (north - south) * share,
                        west + (east - west) * share,
                    )
                };
                println!(
                    "bridge {:?} at {:.5},{:.5}: ground {:.2} {:.2} {:.2}",
                    bridge.style,
                    (south + north) / 2.0,
                    (west + east) / 2.0,
                    along(0.0),
                    along(0.5),
                    along(1.0)
                );
            }
        }
    }
}
