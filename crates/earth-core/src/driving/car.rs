use std::f64::consts::TAU;

use glam::DVec2;

use super::gears::Gearbox;
use super::road::{Road, Surface};

pub const WHEELBASE_M: f64 = 2.55;
pub const TRACK_M: f64 = 1.48;
pub const WHEEL_RADIUS_M: f64 = 0.31;
pub const CIRCLE_RADIUS_M: f64 = 0.88;
pub const CIRCLE_OFFSET_M: f64 = 1.07;
pub const KERB_M: f64 = 0.18;
pub const ROOF_M: f64 = 1.55;

const GRAVITY_M_S2: f64 = 9.81;
const MASS_KG: f64 = 1_100.0;
const POWER_W: f64 = 43_500.0;
const DRAG_KG_M: f64 = 0.42;
const MOST_DRIVE_M_S2: f64 = 3.5;
const MOST_REVERSE_M_S2: f64 = 2.0;
const FASTEST_REVERSE_M_S: f64 = 7.0;
const BRAKE_M_S2: f64 = 8.0;
const HAND_BRAKE_M_S2: f64 = 5.0;
const SLOWING_TO_LIMIT_M_S2: f64 = 3.0;
const HELD_BELOW_M_S: f64 = 0.35;
const MOST_STEER_RAD: f64 = 0.553;
const LATERAL_M_S2: f64 = 6.4;
const STEER_RAD_S: f64 = 1.4;
const STEER_BACK_RAD_S: f64 = 2.4;
const SUBSTEP_S: f64 = 1.0 / 120.0;
const LONGEST_STEP_S: f64 = 0.25;
const PUSHES: usize = 4;
const TOLERATED_OVERLAP_M: f64 = 0.02;
const STOPPED_BY_ANGLE: f64 = 0.8;
const SCRAPE_PER_S: f64 = 6.0;
const CLIMB_AT_M_S: f64 = 2.5;
const CLIMB_FROM_M: f64 = 0.08;
const CLIMB_BRAKE_M_S2: f64 = 25.0;
const CLIMBING_S: f64 = 0.25;
const SLOWEST_WHEEL_M_S: f64 = 1.0;
const WHEEL_M_S_PER_SPEED: f64 = 0.35;
const SNAPS_OVER_M: f64 = 1.2;
const LEAN_STIFFNESS: f64 = 60.0;
const LEAN_DAMPING: f64 = 11.0;
const DIVE_PER_M_S2: f64 = 0.005;
const ROLL_PER_M_S2: f64 = 0.007;
const MOST_LEAN_RAD: f64 = 0.06;

pub(super) const WHEELS: [DVec2; 4] = [
    DVec2::new(-TRACK_M / 2.0, WHEELBASE_M / 2.0),
    DVec2::new(TRACK_M / 2.0, WHEELBASE_M / 2.0),
    DVec2::new(-TRACK_M / 2.0, -WHEELBASE_M / 2.0),
    DVec2::new(TRACK_M / 2.0, -WHEELBASE_M / 2.0),
];
const CORNERS: [DVec2; 4] = [
    DVec2::new(-0.82, 1.9),
    DVec2::new(0.82, 1.9),
    DVec2::new(-0.82, -1.9),
    DVec2::new(0.82, -1.9),
];

#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub accelerate: bool,
    pub reverse: bool,
    pub steer: f64,
    pub hand_brake: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spring {
    angle: f64,
    rate: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Car {
    pub at: DVec2,
    pub heading: f64,
    pub speed: f64,
    pub steer: f64,
    pub wheels: [f64; 4],
    pub height: f64,
    pub pitch: f64,
    pub roll: f64,
    pub spin: f64,
    pub gearbox: Gearbox,
    pub surface: Surface,
    pub is_braking: bool,
    pub is_touching: bool,
    pub hits: u32,
    dive: Spring,
    sway: Spring,
    climbing_s: f64,
}

impl Spring {
    fn follow(&mut self, target: f64, seconds: f64) {
        let target = target.clamp(-MOST_LEAN_RAD, MOST_LEAN_RAD);
        self.rate += (LEAN_STIFFNESS * (target - self.angle) - LEAN_DAMPING * self.rate) * seconds;
        self.angle += self.rate * seconds;
    }
}

fn toward(value: f64, target: f64, step: f64) -> f64 {
    value + (target - value).clamp(-step, step)
}

impl Car {
    pub fn parked(at: DVec2, heading: f64, road: &dyn Road) -> Self {
        let mut car = Self {
            at,
            heading,
            ..Self::default()
        };
        let feet = road.ground(at, f64::NEG_INFINITY).height_m;
        car.wheels = [feet; 4];
        car.wheels = WHEELS.map(|wheel| road.ground(car.world(wheel), feet).height_m);
        car.surface = road.ground(at, feet).surface;
        car.settle_on_wheels();
        car
    }

    pub fn ahead(&self) -> DVec2 {
        DVec2::new(self.heading.sin(), self.heading.cos())
    }

    pub fn world(&self, local: DVec2) -> DVec2 {
        let ahead = self.ahead();
        self.at + DVec2::new(ahead.y, -ahead.x) * local.x + ahead * local.y
    }

    pub fn body_pitch(&self) -> f64 {
        self.pitch + self.dive.angle
    }

    pub fn body_roll(&self) -> f64 {
        self.roll + self.sway.angle
    }

    pub fn speed_km_h(&self) -> f64 {
        self.speed.abs() * 3.6
    }

    pub fn step(&mut self, seconds: f64, controls: Controls, road: &dyn Road) {
        let seconds = seconds.clamp(0.0, LONGEST_STEP_S);
        let steps = (seconds / SUBSTEP_S).ceil() as usize;
        for _ in 0..steps {
            self.substep(seconds / steps as f64, controls, road);
        }
    }

    fn substep(&mut self, seconds: f64, controls: Controls, road: &dyn Road) {
        let speed_before = self.speed;
        self.surface = road.ground(self.at, self.height).surface;
        self.pedals(seconds, controls);
        self.steering(seconds, controls.steer);
        let previous = *self;
        let yaw = self.speed * self.steer.tan() / WHEELBASE_M;
        let rear = self.at + self.ahead() * (self.speed * seconds - WHEELBASE_M / 2.0);
        self.heading = (self.heading + yaw * seconds).rem_euclid(TAU);
        self.at = rear + self.ahead() * (WHEELBASE_M / 2.0);
        self.collide(seconds, road, &previous);
        if self.wet_corners(road) > previous.wet_corners(road) {
            self.halt_at(&previous);
        }
        self.rest_wheels(seconds, road);
        let surge = (self.speed - speed_before) / seconds.max(1.0e-6);
        self.dive.follow(surge * DIVE_PER_M_S2, seconds);
        self.sway.follow(-self.speed * yaw * ROLL_PER_M_S2, seconds);
        self.spin = (self.spin + self.speed * seconds / WHEEL_RADIUS_M).rem_euclid(TAU);
        self.gearbox.follow(self.speed);
    }

    fn pedals(&mut self, seconds: f64, controls: Controls) {
        let grip = self.surface.grip();
        let is_driving_forward = controls.accelerate && self.speed > -HELD_BELOW_M_S;
        let is_backing = controls.reverse && !controls.accelerate && self.speed < HELD_BELOW_M_S;
        let brakes =
            (controls.accelerate && !is_driving_forward) || (controls.reverse && !is_backing);
        self.is_braking = brakes || controls.hand_brake;
        let engine = if controls.hand_brake {
            0.0
        } else if is_driving_forward {
            (POWER_W / (MASS_KG * self.speed.abs().max(1.0))).min(MOST_DRIVE_M_S2 * grip.traction)
        } else if is_backing && self.speed > -FASTEST_REVERSE_M_S {
            -MOST_REVERSE_M_S2
        } else {
            0.0
        };
        let gravity = -GRAVITY_M_S2 * self.pitch.sin();
        let mut resistance =
            grip.rolling * GRAVITY_M_S2 + DRAG_KG_M * self.speed * self.speed / MASS_KG;
        if brakes {
            resistance += BRAKE_M_S2 * grip.traction;
        }
        if controls.hand_brake {
            resistance += HAND_BRAKE_M_S2 * grip.traction;
        }
        if self.speed.abs() > grip.top_speed_m_s {
            resistance += SLOWING_TO_LIMIT_M_S2;
        }
        let is_coasting = engine == 0.0;
        if is_coasting && self.speed.abs() < HELD_BELOW_M_S {
            self.speed = 0.0;
            return;
        }
        let pushed = self.speed + (engine + gravity) * seconds;
        self.speed = toward(pushed, 0.0, resistance * seconds);
    }

    fn steering(&mut self, seconds: f64, input: f64) {
        let limit = (LATERAL_M_S2 * self.surface.grip().traction * WHEELBASE_M
            / self.speed.powi(2).max(1.0e-6))
        .atan()
        .min(MOST_STEER_RAD);
        let target = input.clamp(-1.0, 1.0) * limit;
        let rate = if target.abs() < self.steer.abs() {
            STEER_BACK_RAD_S
        } else {
            STEER_RAD_S
        };
        self.steer = toward(self.steer, target, rate * seconds).clamp(-limit, limit);
    }

    fn circles(&self) -> [DVec2; 2] {
        [CIRCLE_OFFSET_M, -CIRCLE_OFFSET_M].map(|offset| self.at + self.ahead() * offset)
    }

    fn overlaps(&self, road: &dyn Road, previous: &Self) -> [DVec2; 2] {
        let [front, rear] = self.circles();
        let [front_before, rear_before] = previous.circles();
        [(front, front_before), (rear, rear_before)].map(|(at, from)| {
            road.contact(at, from, self.height, CIRCLE_RADIUS_M)
                .unwrap_or(DVec2::ZERO)
        })
    }

    fn collide(&mut self, seconds: f64, road: &dyn Road, previous: &Self) {
        let mut total = DVec2::ZERO;
        for _ in 0..PUSHES {
            let pushes = self.overlaps(road, previous);
            if pushes == [DVec2::ZERO; 2] {
                break;
            }
            total += pushes[0] + pushes[1];
            let [front, rear] = self.circles();
            let (front, rear) = (front + pushes[0], rear + pushes[1]);
            let along = front - rear;
            self.heading = along.x.atan2(along.y).rem_euclid(TAU);
            self.at = (front + rear) / 2.0;
        }
        let is_touching = total != DVec2::ZERO;
        if is_touching && !previous.is_touching {
            self.hits += 1;
        }
        self.is_touching = is_touching;
        if !is_touching {
            return;
        }
        let is_stuck = self
            .overlaps(road, previous)
            .iter()
            .any(|push| push.length() > TOLERATED_OVERLAP_M);
        if is_stuck {
            self.halt_at(previous);
            return;
        }
        let travel = self.ahead() * self.speed.signum();
        let into = (-total.normalize_or_zero().dot(travel)).clamp(0.0, 1.0);
        if into > STOPPED_BY_ANGLE {
            self.speed = 0.0;
        } else {
            self.speed *= 1.0 - (into * into * SCRAPE_PER_S * seconds).min(1.0);
        }
    }

    fn halt_at(&mut self, previous: &Self) {
        self.at = previous.at;
        self.heading = previous.heading;
        self.speed = 0.0;
        self.is_touching = true;
    }

    fn wet_corners(&self, road: &dyn Road) -> usize {
        CORNERS
            .iter()
            .filter(|corner| road.is_water(self.world(**corner)))
            .count()
    }

    fn rest_wheels(&mut self, seconds: f64, road: &dyn Road) {
        let mut rate = (self.speed.abs() * WHEEL_M_S_PER_SPEED).max(SLOWEST_WHEEL_M_S);
        if self.climbing_s > 0.0 {
            rate = SLOWEST_WHEEL_M_S;
        }
        for (index, wheel) in WHEELS.into_iter().enumerate() {
            let held = self.wheels[index];
            let ground = road.ground(self.world(wheel), held).height_m;
            if ground - held > CLIMB_FROM_M {
                self.climbing_s = CLIMBING_S;
            }
            self.wheels[index] = if (ground - held).abs() > SNAPS_OVER_M {
                ground
            } else {
                toward(held, ground, rate * seconds)
            };
        }
        self.climbing_s = (self.climbing_s - seconds).max(0.0);
        if self.climbing_s > 0.0 && self.speed.abs() > CLIMB_AT_M_S {
            self.speed = toward(
                self.speed,
                CLIMB_AT_M_S * self.speed.signum(),
                CLIMB_BRAKE_M_S2 * seconds,
            );
        }
        self.settle_on_wheels();
    }

    fn settle_on_wheels(&mut self) {
        let [front_left, front_right, rear_left, rear_right] = self.wheels;
        self.height = self.wheels.iter().sum::<f64>() / 4.0;
        self.pitch =
            ((front_left + front_right - rear_left - rear_right) / 2.0 / WHEELBASE_M).atan();
        self.roll = ((front_left + rear_left - front_right - rear_right) / 2.0 / TRACK_M).atan();
    }
}
