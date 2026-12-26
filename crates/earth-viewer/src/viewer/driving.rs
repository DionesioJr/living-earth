use std::path::Path;
use std::sync::Arc;

use earth_core::collision::World;
use earth_core::driving::{Car, Controls, Road, Spot, StreetIndex};

use super::{MIN_CLEARANCE_M, Viewer};
use crate::camera::{CameraMode, Pose};
use crate::car::{
    Arrival, Driving, NearStreets, Ride, SceneInput, Stage, Streetscape, WaterMap, surface_height,
};
use crate::layers::car::CarScene;
use crate::renderer::Environment;

const FARTHEST_STREET_M: f64 = 300.0;
const FRAMES_BEFORE_PLACING: u32 = 3;
const NO_STREET: &str = "Nenhuma rua a menos de 300 m: o carro precisa de uma rua";
const TRIED_SPOTS: usize = 400;

pub(super) struct Garage {
    streets: NearStreets,
    water: WaterMap,
    street_name: Option<String>,
    index: Option<Arc<StreetIndex>>,
}

impl Garage {
    pub(super) fn open(regions: &Path) -> Result<Self, String> {
        Ok(Self {
            streets: NearStreets::open(&crate::streets::regions_folder(regions))
                .map_err(|error| error.to_string())?,
            water: WaterMap::default(),
            street_name: None,
            index: None,
        })
    }

    pub(super) fn street_name(&self) -> Option<&str> {
        self.street_name.as_deref()
    }
}

fn is_free(road: &dyn Road, car: &Car) -> bool {
    let mut tried = *car;
    tried.step(1.0 / 60.0, Controls::default(), road);
    !tried.is_touching
}

impl Viewer {
    pub fn toggle_driving(&mut self) {
        self.enter_mode(if self.camera.mode() == CameraMode::Car {
            CameraMode::Free
        } else {
            CameraMode::Car
        });
    }

    pub fn switch_view(&mut self) {
        if self.camera.mode() == CameraMode::Car {
            self.camera.switch_car_view();
        } else {
            self.show_system();
        }
    }

    pub(super) fn arriving(&self) -> usize {
        usize::from(
            self.camera
                .ride()
                .is_some_and(|ride| ride.driving().is_none()),
        )
    }

    fn road_height(&self, latitude: f64, longitude: f64) -> f64 {
        self.floor_below(latitude, longitude)
    }

    fn streets_around(&mut self, latitude: f64, longitude: f64) -> Option<Arc<StreetIndex>> {
        match self.garage.streets.around(latitude, longitude) {
            Ok(index) => {
                self.garage.index = Some(index.clone());
                Some(index)
            }
            Err(error) => {
                self.problem = Some(error.to_string());
                None
            }
        }
    }

    pub(super) fn drive(&mut self, seconds: f64, world: &World) {
        let Some(ride) = self.camera.ride().copied() else {
            return;
        };
        match ride.stage {
            Stage::Arriving(arrival) => self.arrive_in_car(world, arrival),
            Stage::Driving(driving) => self.drive_on(seconds, world, ride, driving),
        }
    }

    fn arrive_in_car(&mut self, world: &World, mut arrival: Arrival) {
        let Arrival {
            latitude,
            longitude,
            heading_deg,
            ..
        } = arrival;
        arrival.frames += 1;
        let has_relief =
            self.elevation(latitude, longitude).is_some() || self.catalog.layers.is_empty();
        if arrival.frames < FRAMES_BEFORE_PLACING || self.solids.pending() > 0 || !has_relief {
            if let Some(ride) = self.camera.ride_mut() {
                ride.stage = Stage::Arriving(arrival);
            }
            return;
        }
        let Some(streets) = self.streets_around(latitude, longitude) else {
            return;
        };
        let spots = streets.spots(latitude, longitude, heading_deg, FARTHEST_STREET_M);
        match self.park(world, &streets, &spots) {
            Some(driving) => self.camera.carry(driving),
            None => {
                self.camera.leave_car();
                if arrival.from == CameraMode::Orbit {
                    self.enter_mode(CameraMode::Orbit);
                }
                self.notice = Some(NO_STREET.to_owned());
            }
        }
    }

    fn park(&self, world: &World, streets: &StreetIndex, spots: &[Spot]) -> Option<Driving> {
        let height = |latitude, longitude| self.road_height(latitude, longitude);
        let water = |latitude, longitude| {
            self.garage
                .water
                .is_water(&self.water.atlas, latitude, longitude)
        };
        let road = Streetscape {
            world,
            streets,
            road_height: &height,
            is_water: &water,
        };
        spots.iter().take(TRIED_SPOTS).find_map(|spot| {
            let at = world.local(spot.latitude, spot.longitude, 0.0).truncate();
            let heading = spot.heading_deg.to_radians();
            let car = Car::parked(at, heading, &road);
            let is_inside = world.is_inside_building(at, car.height + 0.2, car.height + 1.5);
            (!is_inside && is_free(&road, &car)).then_some(Driving {
                latitude: spot.latitude,
                longitude: spot.longitude,
                car,
                chase_heading: heading,
                chase_eye: None,
            })
        })
    }

    fn drive_on(&mut self, seconds: f64, world: &World, mut ride: Ride, mut driving: Driving) {
        let Some(streets) = self.streets_around(driving.latitude, driving.longitude) else {
            return;
        };
        let keys = self.keys;
        let takes_keys = self.menu.is_none() && self.ui.panel.is_none();
        let axis = |on: bool| f64::from(u8::from(on && takes_keys));
        let controls = Controls {
            accelerate: keys.forward && takes_keys,
            reverse: keys.back && takes_keys,
            steer: axis(keys.right) - axis(keys.left),
            hand_brake: keys.hand_brake && takes_keys,
        };
        {
            let height = |latitude, longitude| self.road_height(latitude, longitude);
            let water = |latitude, longitude| {
                self.garage
                    .water
                    .is_water(&self.water.atlas, latitude, longitude)
            };
            let road = Streetscape {
                world,
                streets: &streets,
                road_height: &height,
                is_water: &water,
            };
            driving.car.at = world
                .local(driving.latitude, driving.longitude, 0.0)
                .truncate();
            driving.car.step(seconds, controls, &road);
            (driving.latitude, driving.longitude) = world.geographic(driving.car.at);
        }
        ride.stage = Stage::Driving(driving);
        ride.ease(seconds);
        if let Stage::Driving(eased) = ride.stage {
            driving = eased;
        }
        driving.chase_eye = Some(self.chase_eye(world, &ride, &driving));
        self.garage.street_name = streets
            .at(driving.latitude, driving.longitude)
            .and_then(|hit| hit.name.map(str::to_owned));
        if let Some(held) = self.camera.ride_mut() {
            *held = ride;
        }
        self.camera.carry(driving);
    }

    fn chase_eye(
        &self,
        world: &World,
        ride: &Ride,
        driving: &Driving,
    ) -> earth_core::geodesy::Geodetic {
        let target = Ride::chase_target(driving);
        let from = world.local(target.latitude_deg, target.longitude_deg, target.height_m);
        let wanted = from + ride.chase_offset(driving);
        let reached = world.slide(from, wanted, Ride::chase_radius_m());
        let (latitude, longitude) = world.geographic(reached.truncate());
        let floor = self.road_height(latitude, longitude) + MIN_CLEARANCE_M / 2.0;
        earth_core::geodesy::Geodetic::new(latitude, longitude, reached.z.max(floor))
    }

    pub(super) fn car_scene(&self, pose: &Pose, environment: &Environment) -> Option<CarScene> {
        let ride = self.camera.ride()?;
        let driving = ride.driving()?;
        let floor = |latitude, longitude| self.road_height(latitude, longitude);
        let height = |latitude, longitude| {
            let hit = self
                .garage
                .index
                .as_ref()
                .and_then(|streets| streets.at(latitude, longitude));
            surface_height(&floor, hit.as_ref(), latitude, longitude)
        };
        let elevation = pose.geodetic.up().dot(environment.sun_direction);
        let night = if environment.uses_real_sun {
            1.0 - super::smoothstep(-0.04, 0.12, elevation)
        } else {
            0.0
        };
        Some(crate::car::scene(
            driving,
            &SceneInput {
                eye: pose.eye,
                view: ride.view,
                sun: environment.sun_direction,
                uses_real_sun: environment.uses_real_sun,
                night,
                road_height: &height,
            },
        ))
    }
}
