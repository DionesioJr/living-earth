use std::f64::consts::FRAC_PI_2;

use glam::DVec2;

use super::*;
use crate::vector_tiles::{Street, StreetClass};

const FRAME_S: f64 = 1.0 / 60.0;

#[derive(Default)]
struct Field {
    slope: f64,
    kerb_from_north: Option<(f64, f64)>,
    wall_from_north: Option<f64>,
    water_from_north: Option<f64>,
}

impl Road for Field {
    fn ground(&self, at: DVec2, _feet: f64) -> Ground {
        let kerb = self
            .kerb_from_north
            .filter(|(from, _)| at.y > *from)
            .map_or(0.0, |(_, height)| height);
        Ground {
            height_m: at.y * self.slope + kerb,
            surface: Surface::Asphalt,
        }
    }

    fn contact(&self, at: DVec2, _from: DVec2, _feet: f64, radius: f64) -> Option<DVec2> {
        let depth = at.y + radius - self.wall_from_north?;
        (depth > 0.0).then(|| DVec2::new(0.0, -depth))
    }

    fn is_water(&self, at: DVec2) -> bool {
        self.water_from_north.is_some_and(|from| at.y > from)
    }
}

fn accelerate() -> Controls {
    Controls {
        accelerate: true,
        ..Controls::default()
    }
}

fn reverse() -> Controls {
    Controls {
        reverse: true,
        ..Controls::default()
    }
}

fn drive(car: &mut Car, seconds: f64, controls: Controls, road: &Field) {
    for _ in 0..(seconds / FRAME_S).round() as usize {
        car.step(FRAME_S, controls, road);
    }
}

fn parked(road: &Field) -> Car {
    Car::parked(DVec2::ZERO, 0.0, road)
}

#[test]
fn starts_like_an_ordinary_car_and_tops_near_160_km_h() {
    let road = Field::default();
    let mut car = parked(&road);
    drive(&mut car, 3.0, accelerate(), &road);
    assert!(
        (25.0..45.0).contains(&car.speed_km_h()),
        "{}",
        car.speed_km_h()
    );
    drive(&mut car, 12.0, accelerate(), &road);
    assert!(car.speed_km_h() > 100.0, "{}", car.speed_km_h());
    drive(&mut car, 120.0, accelerate(), &road);
    assert!(
        (152.0..168.0).contains(&car.speed_km_h()),
        "{}",
        car.speed_km_h()
    );
    assert_eq!(car.gearbox.gear, Gear::Forward(5));
}

#[test]
fn brakes_to_a_stop_and_then_reverses() {
    let road = Field::default();
    let mut car = parked(&road);
    drive(&mut car, 8.0, accelerate(), &road);
    let (from, speed) = (car.at.y, car.speed);
    while car.speed > 0.0 {
        car.step(FRAME_S, reverse(), &road);
    }
    let braking = car.at.y - from;
    assert!(
        braking < speed * speed / (2.0 * 7.0),
        "{braking} m from {speed} m/s"
    );
    drive(&mut car, 3.0, reverse(), &road);
    assert!(car.speed < -2.0 && car.speed >= -7.1, "{}", car.speed);
    assert_eq!(car.gearbox.gear, Gear::Reverse);
    drive(&mut car, 3.0, Controls::default(), &road);
    drive(&mut car, 90.0, Controls::default(), &road);
    assert_eq!((car.speed, car.gearbox.gear), (0.0, Gear::Neutral));
}

#[test]
fn turns_in_a_circle_of_about_11_m() {
    let road = Field::default();
    let mut car = parked(&road);
    let controls = Controls {
        steer: 1.0,
        ..accelerate()
    };
    drive(&mut car, 0.8, controls, &road);
    let coast = Controls {
        steer: 1.0,
        ..Controls::default()
    };
    let mut points = Vec::new();
    let mut turned = 0.0;
    while turned < std::f64::consts::TAU {
        let before = car.heading;
        if car.speed < 2.0 {
            car.step(FRAME_S, controls, &road);
        } else {
            car.step(FRAME_S, coast, &road);
        }
        turned += (car.heading - before).rem_euclid(std::f64::consts::TAU);
        points.push(car.world(DVec2::new(-TRACK_M / 2.0, WHEELBASE_M / 2.0)));
    }
    let span = |axis: fn(DVec2) -> f64| {
        let values = points.iter().map(|point| axis(*point));
        values.clone().fold(f64::MIN, f64::max) - values.fold(f64::MAX, f64::min)
    };
    for diameter in [span(|p| p.x), span(|p| p.y)] {
        assert!((10.4..11.6).contains(&diameter), "{diameter}");
    }
}

#[test]
fn stands_still_on_a_slope() {
    for slope in [0.2, -0.2] {
        let road = Field {
            slope,
            ..Field::default()
        };
        let mut car = parked(&road);
        drive(&mut car, 20.0, Controls::default(), &road);
        assert_eq!(car.at, DVec2::ZERO);
        assert!((car.pitch - slope.atan()).abs() < 0.01);
    }
}

#[test]
fn a_flat_road_never_moves_the_body_in_steps() {
    let road = Field::default();
    let mut car = parked(&road);
    let mut previous = car.height;
    for frame in 0..600 {
        let controls = if frame < 400 { accelerate() } else { reverse() };
        car.step(FRAME_S, controls, &road);
        assert!((car.height - previous).abs() < 0.02);
        previous = car.height;
    }
}

#[test]
fn climbs_a_low_kerb_slowly_and_without_a_jump() {
    let road = Field {
        kerb_from_north: Some((12.0, 0.15)),
        ..Field::default()
    };
    let mut car = parked(&road);
    let mut previous = car.height;
    let mut slowest_on_kerb = f64::MAX;
    for _ in 0..420 {
        car.step(FRAME_S, accelerate(), &road);
        assert!(car.height - previous < 0.03, "{}", car.height - previous);
        previous = car.height;
        if (11.0..14.0).contains(&car.at.y) {
            slowest_on_kerb = slowest_on_kerb.min(car.speed);
        }
    }
    assert!(slowest_on_kerb < 4.0, "{slowest_on_kerb}");
    assert!((car.height - 0.15).abs() < 1.0e-3);
}

#[test]
fn a_wall_stops_a_head_on_car_and_lets_it_slide_at_an_angle() {
    let road = Field {
        wall_from_north: Some(20.0),
        ..Field::default()
    };
    let mut car = parked(&road);
    drive(&mut car, 10.0, accelerate(), &road);
    assert!(car.speed.abs() < 0.5 && car.hits >= 1, "{}", car.speed);
    assert!(
        car.at.y + CIRCLE_OFFSET_M + CIRCLE_RADIUS_M <= 20.03,
        "{}",
        car.at.y
    );
    let mut car = Car::parked(DVec2::new(0.0, 5.0), FRAC_PI_2 - 0.4, &road);
    drive(&mut car, 8.0, accelerate(), &road);
    assert!(car.at.x > 40.0, "{}", car.at.x);
    assert!(car.at.y + CIRCLE_RADIUS_M <= 20.03, "{}", car.at.y);
}

#[test]
fn never_drives_into_water() {
    let road = Field {
        water_from_north: Some(15.0),
        ..Field::default()
    };
    let mut car = parked(&road);
    drive(&mut car, 10.0, accelerate(), &road);
    assert!(car.at.y + 1.9 <= 15.0, "{}", car.at.y);
    assert_eq!(car.speed, 0.0);
}

#[test]
fn the_spot_is_in_the_right_lane_along_the_street() {
    let street = Street {
        id: 1,
        name: Some("Rua de Teste".to_owned()),
        class: StreetClass::Residential,
        bridge: false,
        tunnel: false,
        oneway: false,
        layer: 0,
        source_width_m: Some(7.0),
        points: vec![[-34.9, -8.0], [-34.9, -7.999]],
        marks: Default::default(),
    };
    let index = StreetIndex::new(-8.0, -34.9, &[street]);
    for (heading, side) in [(10.0, 1.0), (170.0, -1.0)] {
        let spot = index.spots(-7.9995, -34.8995, heading, 300.0)[0];
        let east = (spot.longitude + 34.9) * 111_320.0 * (-8.0_f64).to_radians().cos();
        assert!((east - side * 1.75).abs() < 0.05, "{east}");
        let expected = if side > 0.0 { 0.0 } else { 180.0 };
        assert!((spot.heading_deg - expected).abs() < 0.5);
    }
    let hit = index.at(-7.9995, -34.9).unwrap();
    assert_eq!(hit.name, Some("Rua de Teste"));
    assert!(index.at(-7.9995, -34.899).is_none());
}
