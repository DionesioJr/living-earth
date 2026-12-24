use earth_core::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M, wrap_longitude};

use crate::walker::Motion;

pub const DEFAULT_HEIGHT_M: f64 = 50.0;
pub const DEFAULT_SPEED_KM_H: f64 = 150.0;
pub const HEIGHTS_M: std::ops::RangeInclusive<f64> = 5.0..=5_000.0;
pub const SPEEDS_KM_H: std::ops::RangeInclusive<f64> = 10.0..=1_000.0;
pub const STARTING_PITCH_DEG: f64 = -8.0;
pub const TOUR_NAME: &str = "Passeio de helicóptero pelo Recife";
const KM_H_PER_M_S: f64 = 3.6;
const LOOK_STEP_M: f64 = 20.0;
const LOOK_STEPS: usize = 125;
const CLIMB_SLOPE: f64 = 0.5;
const HEIGHT_RESPONSE: f64 = 1.5;
const REACTION_TIMES: f64 = 2.0;
const SMALLEST_CLEARANCE: f64 = 0.4;
const HEIGHT_CHANGE_PER_SECOND: f64 = 0.8;
const TURN_DEG_PER_SECOND: f64 = 40.0;
const TOUR_TURN_DEG_PER_SECOND: f64 = 14.0;
const TOUR_TURN_RESPONSE: f64 = 0.8;
const ARRIVAL_M: f64 = 250.0;

const TOUR: [(f64, f64); 27] = [
    (-8.170, -34.911),
    (-8.150, -34.904),
    (-8.130, -34.896),
    (-8.110, -34.886),
    (-8.095, -34.879),
    (-8.080, -34.873),
    (-8.060, -34.865),
    (-8.040, -34.862),
    (-8.020, -34.846),
    (-8.000, -34.836),
    (-8.040, -34.862),
    (-8.0672, -34.8729),
    (-8.0705, -34.8880),
    (-8.0681, -34.8986),
    (-8.0398, -34.9046),
    (-8.0430, -34.9192),
    (-8.0271, -34.9325),
    (-8.0288, -34.9549),
    (-8.0480, -34.9634),
    (-8.0597, -34.9857),
    (-8.0515, -34.9934),
    (-8.0410, -35.0478),
    (-8.0310, -35.0736),
    (-8.0609, -35.0447),
    (-8.1062, -35.0801),
    (-8.1474, -35.0787),
    (-8.1632, -35.0911),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Helicopter {
    pub height_above_ground_m: f64,
    pub speed_m_s: f64,
    pub is_moving: bool,
    next_stop: Option<usize>,
}

pub struct GroundAhead {
    heights: Vec<f64>,
}

impl GroundAhead {
    pub fn measure(
        latitude: f64,
        longitude: f64,
        heading: f64,
        surface: impl Fn(f64, f64) -> f64,
    ) -> Self {
        let heights = (0..=LOOK_STEPS)
            .map(|step| {
                let distance = step as f64 * LOOK_STEP_M;
                let (latitude, longitude) = moved(latitude, longitude, heading, distance);
                surface(latitude, longitude)
            })
            .collect();
        Self { heights }
    }

    fn below(&self) -> f64 {
        self.heights[0]
    }
}

impl Helicopter {
    pub fn new(height_above_ground_m: f64, speed_km_h: f64) -> Self {
        Self {
            height_above_ground_m,
            speed_m_s: speed_km_h / KM_H_PER_M_S,
            is_moving: true,
            next_stop: None,
        }
    }

    pub fn touring() -> Self {
        Self {
            next_stop: Some(1),
            ..Self::new(DEFAULT_HEIGHT_M, DEFAULT_SPEED_KM_H)
        }
    }

    pub fn tour_start() -> (f64, f64, f64) {
        let (latitude, longitude) = TOUR[0];
        let (heading, _) = course(TOUR[0], TOUR[1]);
        (latitude, longitude, heading)
    }

    pub fn is_touring(&self) -> bool {
        self.next_stop.is_some()
    }

    pub fn leave_tour(&mut self) {
        self.next_stop = None;
    }

    pub fn adjust_speed(&mut self, factor: f64) {
        let speed = self.speed_m_s * KM_H_PER_M_S * factor;
        self.speed_m_s = speed.clamp(*SPEEDS_KM_H.start(), *SPEEDS_KM_H.end()) / KM_H_PER_M_S;
    }

    pub fn steer(
        &mut self,
        seconds: f64,
        motion: Motion,
        position: (f64, f64),
        heading: f64,
    ) -> f64 {
        let growth = (motion.up * HEIGHT_CHANGE_PER_SECOND * seconds).exp();
        self.height_above_ground_m =
            (self.height_above_ground_m * growth).clamp(*HEIGHTS_M.start(), *HEIGHTS_M.end());
        if motion.right != 0.0 {
            self.leave_tour();
        }
        let turn = match self.next_stop {
            Some(stop) if self.is_moving => {
                let (mut toward, distance) = course(position, TOUR[stop]);
                if distance < ARRIVAL_M {
                    let next = (stop + 1) % TOUR.len();
                    self.next_stop = Some(next);
                    (toward, _) = course(position, TOUR[next]);
                }
                let wanted = wrap_longitude(toward - heading) * TOUR_TURN_RESPONSE;
                wanted.clamp(-TOUR_TURN_DEG_PER_SECOND, TOUR_TURN_DEG_PER_SECOND)
            }
            _ => motion.right * TURN_DEG_PER_SECOND,
        };
        (heading + turn * seconds).rem_euclid(360.0)
    }

    pub fn advance(&self, seconds: f64, position: (f64, f64), heading: f64) -> (f64, f64) {
        if self.is_moving {
            moved(position.0, position.1, heading, self.speed_m_s * seconds)
        } else {
            position
        }
    }

    pub fn next_height(&self, seconds: f64, height: f64, ground: &GroundAhead) -> f64 {
        let reaction_m = if self.is_moving {
            REACTION_TIMES * self.speed_m_s / HEIGHT_RESPONSE
        } else {
            0.0
        };
        let ahead = if self.is_moving {
            ground.heights.len()
        } else {
            1
        };
        let target = ground.heights[..ahead]
            .iter()
            .enumerate()
            .map(|(step, surface)| {
                let distance = step as f64 * LOOK_STEP_M;
                surface - CLIMB_SLOPE * (distance - reaction_m).max(0.0)
            })
            .fold(f64::NEG_INFINITY, f64::max)
            + self.height_above_ground_m;
        let next = height + (target - height) * (1.0 - (-HEIGHT_RESPONSE * seconds).exp());
        next.max(ground.below() + self.height_above_ground_m * SMALLEST_CLEARANCE)
    }
}

fn moved(latitude: f64, longitude: f64, heading: f64, distance: f64) -> (f64, f64) {
    let (sin, cos) = heading.to_radians().sin_cos();
    let north = (distance * cos / SEMI_MAJOR_AXIS_M).to_degrees();
    let latitude = (latitude + north).clamp(-89.9, 89.9);
    let parallel = SEMI_MAJOR_AXIS_M * latitude.to_radians().cos();
    let east = (distance * sin / parallel).to_degrees();
    (latitude, wrap_longitude(longitude + east))
}

fn course(from: (f64, f64), to: (f64, f64)) -> (f64, f64) {
    let frame = Geodetic::new(from.0, from.1, 0.0).enu_frame();
    let local = frame.from_ecef(Geodetic::new(to.0, to.1, 0.0).to_ecef());
    (local.x.atan2(local.y).to_degrees(), local.x.hypot(local.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME_SECONDS: f64 = 1.0 / 60.0;

    struct Flight {
        lowest_clearance: f64,
        highest_clearance: f64,
        visited: Vec<(f64, f64)>,
    }

    fn fly(
        mut helicopter: Helicopter,
        start: (f64, f64, f64),
        seconds: f64,
        ground: impl Fn(f64, f64) -> f64,
    ) -> Flight {
        let (mut position, mut heading) = ((start.0, start.1), start.2);
        let mut height = ground(position.0, position.1) + helicopter.height_above_ground_m;
        let mut flight = Flight {
            lowest_clearance: f64::INFINITY,
            highest_clearance: 0.0,
            visited: Vec::new(),
        };
        for _ in 0..(seconds / FRAME_SECONDS) as usize {
            heading = helicopter.steer(FRAME_SECONDS, Motion::default(), position, heading);
            position = helicopter.advance(FRAME_SECONDS, position, heading);
            let ahead = GroundAhead::measure(position.0, position.1, heading, &ground);
            height = helicopter.next_height(FRAME_SECONDS, height, &ahead);
            let clearance = height - ground(position.0, position.1);
            flight.lowest_clearance = flight.lowest_clearance.min(clearance);
            flight.highest_clearance = flight.highest_clearance.max(clearance);
            flight.visited.push(position);
        }
        flight
    }

    #[test]
    fn holds_the_requested_height_over_flat_ground() {
        for (height, speed) in [(50.0, 150.0), (20.0, 250.0), (300.0, 900.0)] {
            let flight = fly(
                Helicopter::new(height, speed),
                (-8.1, -35.0, 250.0),
                30.0,
                |_, _| 35.0,
            );
            assert!((flight.lowest_clearance - height).abs() < 1e-6);
            assert!((flight.highest_clearance - height).abs() < 1e-6);
        }
    }

    #[test]
    fn climbs_before_reaching_hills() {
        let hills = |latitude: f64, _: f64| {
            let along = (latitude + 8.1).to_radians() * SEMI_MAJOR_AXIS_M;
            150.0 + 150.0 * (along / 400.0).sin()
        };
        let wall = |latitude: f64, _: f64| if latitude > -8.07 { 400.0 } else { 0.0 };
        for speed in [100.0, 150.0, 250.0, 500.0] {
            let flight = fly(
                Helicopter::new(50.0, speed),
                (-8.1, -35.0, 0.0),
                60.0,
                hills,
            );
            assert!(
                flight.lowest_clearance > 40.0,
                "{speed}: {}",
                flight.lowest_clearance
            );
            let flight = fly(Helicopter::new(50.0, speed), (-8.1, -35.0, 0.0), 60.0, wall);
            assert!(
                flight.lowest_clearance > 40.0,
                "{speed}: {}",
                flight.lowest_clearance
            );
        }
    }

    #[test]
    fn stops_and_turns_on_request() {
        let mut helicopter = Helicopter::new(50.0, 150.0);
        helicopter.is_moving = false;
        assert_eq!(helicopter.advance(1.0, (-8.0, -35.0), 90.0), (-8.0, -35.0));
        let right = Motion {
            right: 1.0,
            ..Motion::default()
        };
        assert_eq!(helicopter.steer(0.5, right, (-8.0, -35.0), 350.0), 10.0);
        let up = Motion {
            up: 1.0,
            ..Motion::default()
        };
        helicopter.steer(1.0, up, (-8.0, -35.0), 0.0);
        assert!(helicopter.height_above_ground_m > 100.0);
    }

    #[test]
    fn tour_passes_every_stop_and_repeats() {
        let (latitude, longitude, heading) = Helicopter::tour_start();
        let length: f64 = (0..TOUR.len())
            .map(|stop| course(TOUR[stop], TOUR[(stop + 1) % TOUR.len()]).1)
            .sum();
        let helicopter = Helicopter::touring();
        let seconds = length / helicopter.speed_m_s * 1.1;
        let start = (latitude, longitude, heading);
        let flight = fly(helicopter, start, seconds, |_, _| 0.0);
        for stop in TOUR {
            let nearest = flight
                .visited
                .iter()
                .step_by(20)
                .map(|position| course(*position, stop).1)
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < ARRIVAL_M + 50.0, "{stop:?}: {nearest}");
        }
    }

    #[test]
    fn turning_by_hand_ends_the_tour() {
        let mut helicopter = Helicopter::touring();
        let left = Motion {
            right: -1.0,
            ..Motion::default()
        };
        helicopter.steer(0.1, left, TOUR[0], 0.0);
        assert!(!helicopter.is_touring());
    }
}
