use earth_core::collision::{Footing, World};
use earth_core::solar::Body;
use glam::{DVec2, DVec3};

use super::{Camera, Scene, View};
use crate::walker::{EYE_HEIGHT_M, Walker};

pub const WALKING_RADIUS_M: f64 = 0.4;
pub const FLYING_RADIUS_M: f64 = 0.5;
pub const HELICOPTER_RADIUS_M: f64 = 2.5;
pub const MAP_RADIUS_M: f64 = 2.0;
const GRAVITY_M_S2: f64 = 9.8;
const EASED_FALL_ABOVE_M: f64 = 30.0;
const FALL_RESPONSE: f64 = 4.0;
const CLIMB_RESPONSE: f64 = 15.0;
const ESCAPE_RESPONSE: f64 = 5.0;
const ESCAPE_SPEED_M_S: f64 = 3.0;
const LIFT_RESPONSE: f64 = 4.0;
const NEAR_SEARCH_M: f64 = 30.0;
const NEAR_PER_DISTANCE: f64 = 1.0 / 1.5;
const NEAREST_PLANE_M: f64 = 0.15;
const HALVINGS: u32 = 12;
const CAR_NEAREST_PLANE_M: f64 = 0.08;

#[derive(Clone, Copy)]
struct Place {
    latitude: f64,
    longitude: f64,
    height: f64,
}

#[derive(Clone, Copy)]
struct Moving {
    place: Place,
    feet: f64,
    fall_m_s: f64,
    is_grounded: bool,
    way_out: Option<Place>,
}

#[derive(Clone, Copy)]
pub(super) struct State {
    moving: Option<Moving>,
    map: Option<(View, Place)>,
    pub(super) lift_m: f64,
    near_limit_m: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            moving: None,
            map: None,
            lift_m: 0.0,
            near_limit_m: f64::INFINITY,
        }
    }
}

impl Place {
    fn of(walker: &Walker) -> Self {
        Self {
            latitude: walker.latitude,
            longitude: walker.longitude,
            height: walker.height,
        }
    }

    fn local(self, world: &World) -> DVec3 {
        world.local(self.latitude, self.longitude, self.height)
    }

    fn at(world: &World, point: DVec3) -> Self {
        let (latitude, longitude) = world.geographic(point.truncate());
        Self {
            latitude,
            longitude,
            height: point.z,
        }
    }
}

fn share(response: f64, seconds: f64) -> f64 {
    1.0 - (-response * seconds).exp()
}

fn eased(world: &World, from: DVec3, to: Place, seconds: f64) -> (DVec3, bool) {
    let target = to.local(world);
    let gap = target.distance(from);
    if gap < 0.02 {
        return (target, true);
    }
    let part = share(ESCAPE_RESPONSE, seconds).max((ESCAPE_SPEED_M_S * seconds / gap).min(1.0));
    (from.lerp(target, part), part >= 1.0)
}

impl Camera {
    pub fn near_limit_m(&self) -> f64 {
        if self.ride().is_some_and(|ride| ride.driving().is_some()) {
            return CAR_NEAREST_PLANE_M;
        }
        self.physics.near_limit_m
    }

    pub(super) fn forget_position(&mut self) {
        self.physics.moving = None;
        self.physics.map = None;
    }

    pub fn collide(&mut self, world: &World, seconds: f64, scene: &Scene) {
        if self.view.body != Body::Earth {
            self.physics = State::default();
            return;
        }
        let eye = match self.walker {
            Some(walker) => {
                self.physics.map = None;
                self.physics.lift_m = 0.0;
                self.collide_walker(world, seconds, scene, walker)
            }
            None => {
                self.physics.moving = None;
                self.collide_map(world, seconds, scene)
            }
        };
        self.physics.near_limit_m = if world.is_empty() {
            f64::INFINITY
        } else {
            let above = eye.z - world.top();
            let clear = if above > NEAR_SEARCH_M {
                above
            } else {
                world
                    .nearest(eye, NEAR_SEARCH_M)
                    .map_or(NEAR_SEARCH_M, |(near, _)| near)
            };
            (clear * NEAR_PER_DISTANCE).max(NEAREST_PLANE_M)
        };
    }

    fn collide_walker(
        &mut self,
        world: &World,
        seconds: f64,
        scene: &Scene,
        mut walker: Walker,
    ) -> DVec3 {
        let surface = |at: DVec2| {
            let (latitude, longitude) = world.geographic(at);
            (scene.surface)(latitude, longitude)
        };
        let is_grounded = walker.is_grounded && walker.helicopter.is_none();
        let wanted = Place::of(&walker);
        let previous = self.physics.moving.unwrap_or(Moving {
            place: wanted,
            feet: walker.height - EYE_HEIGHT_M,
            fall_m_s: 0.0,
            is_grounded,
            way_out: None,
        });
        let from = previous.place.local(world);
        let to = wanted.local(world);
        let next = if is_grounded {
            walked(world, seconds, previous, from, to, &surface)
        } else {
            let radius = if walker.helicopter.is_some() {
                HELICOPTER_RADIUS_M
            } else {
                FLYING_RADIUS_M
            };
            flown(
                world, seconds, previous, from, to, radius, &walker, &surface,
            )
        };
        let point = next.place.local(world);
        if point.distance(to) > 1.0e-6 {
            walker.latitude = next.place.latitude;
            walker.longitude = next.place.longitude;
            walker.height = next.place.height;
        }
        self.walker = Some(walker);
        self.earth_focus = (walker.latitude, walker.longitude);
        self.physics.moving = Some(next);
        point
    }

    fn map_eye(&self, view: View, world: &World, scene: &Scene) -> DVec3 {
        let eye = view.pose_from(self.origin(scene.system)).geodetic;
        let floor = (scene.floor)(eye.latitude_deg, eye.longitude_deg) + EYE_HEIGHT_M;
        world.local(eye.latitude_deg, eye.longitude_deg, eye.height_m.max(floor))
    }

    fn collide_map(&mut self, world: &World, seconds: f64, scene: &Scene) -> DVec3 {
        if world.is_empty() {
            self.physics.map = None;
            self.physics.lift_m = 0.0;
            return self.map_eye(self.view, world, scene);
        }
        let previous = self.physics.map;
        let mut eye = self.map_eye(self.view, world, scene);
        let is_still = previous.is_some_and(|(view, place)| {
            place.local(world).distance(eye) < 0.05 && view.range == self.view.range
        });
        if self.flight.is_none()
            && let Some((view, place)) = previous
            && (view.range != self.view.range || view.tilt != self.view.tilt)
        {
            let from = place.local(world);
            if world.is_free(from, MAP_RADIUS_M) && !is_clear(world, from, eye) {
                self.view = self.stopped_in_front(view, from, world, scene);
                self.target_range = self.view.range;
                self.stop_motion();
                eye = self.map_eye(self.view, world, scene);
            }
        }
        let needed = world.free_height(eye, MAP_RADIUS_M) - eye.z;
        let lift = self.physics.lift_m;
        self.physics.lift_m = if needed > lift && !is_still {
            needed
        } else {
            let eased = lift + (needed - lift) * share(LIFT_RESPONSE, seconds);
            if (eased - needed).abs() < 0.02 {
                needed
            } else {
                eased
            }
        };
        self.physics.map = Some((self.view, Place::at(world, eye)));
        eye + DVec3::Z * self.physics.lift_m
    }

    fn stopped_in_front(&self, before: View, from: DVec3, world: &World, scene: &Scene) -> View {
        let after = self.view;
        let between = |part: f64| {
            let mix = |a: f64, b: f64| a + (b - a) * part;
            View {
                latitude: mix(before.latitude, after.latitude),
                longitude: mix(before.longitude, after.longitude),
                heading: before.heading
                    + earth_core::geodesy::wrap_longitude(after.heading - before.heading) * part,
                tilt: mix(before.tilt, after.tilt),
                range: before.range * (after.range / before.range).powf(part),
                ..after
            }
        };
        let (mut free, mut blocked) = (0.0, 1.0);
        for _ in 0..HALVINGS {
            let middle = (free + blocked) / 2.0;
            if is_clear(world, from, self.map_eye(between(middle), world, scene)) {
                free = middle;
            } else {
                blocked = middle;
            }
        }
        if free == 0.0 { before } else { between(free) }
    }
}

fn is_clear(world: &World, from: DVec3, to: DVec3) -> bool {
    world.slide(from, to, MAP_RADIUS_M).distance(to) < 0.05 && world.is_free(to, MAP_RADIUS_M)
}

fn walked(
    world: &World,
    seconds: f64,
    previous: Moving,
    from: DVec3,
    to: DVec3,
    terrain: &dyn Fn(DVec2) -> f64,
) -> Moving {
    let surface = &|at: DVec2| {
        let ground = terrain(at);
        world.pavement(at).map_or(ground, |paved| paved.max(ground))
    };
    let ground = surface(from.truncate());
    let feet = if previous.is_grounded {
        previous.feet.max(ground)
    } else {
        (previous.place.height - EYE_HEIGHT_M).max(ground)
    };
    let footing = Footing {
        at: from.truncate(),
        feet,
    };
    let eye = previous.place.height;
    let way_out = previous
        .way_out
        .filter(|place| {
            let at = place.local(world).truncate();
            world.can_stand(
                Footing {
                    at,
                    feet: surface(at),
                },
                WALKING_RADIUS_M,
            )
        })
        .or_else(|| {
            (!world.can_stand(footing, WALKING_RADIUS_M))
                .then(|| world.place_to_stand(footing, WALKING_RADIUS_M, surface))
                .flatten()
                .map(|free| Place::at(world, free.at.extend(free.feet + EYE_HEIGHT_M)))
        });
    if let Some(target) = way_out {
        let (point, is_there) = eased(world, from.truncate().extend(eye), target, seconds);
        return Moving {
            place: Place::at(world, point),
            feet: surface(point.truncate()),
            fall_m_s: 0.0,
            is_grounded: true,
            way_out: (!is_there).then_some(target),
        };
    }
    let next = world.walk(footing, to.truncate(), WALKING_RADIUS_M, surface);
    let support = world.support(next.at, next.feet, surface(next.at), WALKING_RADIUS_M);
    let (feet, fall_m_s) = if support >= next.feet - 1.0e-3 {
        (support, 0.0)
    } else {
        let speed = previous.fall_m_s + GRAVITY_M_S2 * seconds;
        let eased = (next.feet - support - EASED_FALL_ABOVE_M) * share(FALL_RESPONSE, seconds);
        let feet = (next.feet - (speed * seconds).max(eased)).max(support);
        (feet, if feet > support { speed } else { 0.0 })
    };
    let target = feet + EYE_HEIGHT_M;
    let height = if target > eye {
        eye + (target - eye) * share(CLIMB_RESPONSE, seconds)
    } else {
        target
    };
    Moving {
        place: Place::at(world, next.at.extend(height)),
        feet,
        fall_m_s,
        is_grounded: true,
        way_out: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn flown(
    world: &World,
    seconds: f64,
    previous: Moving,
    from: DVec3,
    to: DVec3,
    radius: f64,
    walker: &Walker,
    surface: &dyn Fn(DVec2) -> f64,
) -> Moving {
    let flying = |place: Place, way_out: Option<Place>| Moving {
        place,
        feet: place.height - EYE_HEIGHT_M,
        fall_m_s: 0.0,
        is_grounded: false,
        way_out,
    };
    let way_out = previous
        .way_out
        .filter(|place| world.is_free(place.local(world), radius))
        .or_else(|| {
            (!world.is_free(from, radius)).then(|| Place::at(world, world.way_out(from, radius)))
        });
    if let Some(target) = way_out {
        let (point, is_there) = eased(world, from, target, seconds);
        return flying(Place::at(world, point), (!is_there).then_some(target));
    }
    let lowest = surface(to.truncate()) + EYE_HEIGHT_M;
    let to = to.truncate().extend(to.z.max(lowest));
    let mut next = world.slide(from, to, radius);
    let lost = next.truncate().distance(to.truncate());
    if walker.helicopter.is_some() && lost > 0.05 {
        let higher = next.truncate().extend(next.z.max(from.z) + lost);
        let climbed = world.slide(next, higher, radius);
        next = world.slide(climbed, to.truncate().extend(climbed.z), radius);
    }
    flying(Place::at(world, next), None)
}

#[cfg(test)]
mod tests;
