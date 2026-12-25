use glam::DVec3;

use super::moon::moon_ecliptic_of_date;
use super::*;
use crate::geodesy::Geodetic;
use crate::time::CivilTime;

fn instant(year: i64, month: u32, day: u32, hour: u32, minute: u32) -> Instant {
    Instant::from_civil(CivilTime {
        year,
        month,
        day,
        hour,
        minute,
    })
}

fn sun(when: Instant) -> DVec3 {
    SolarSystem::at(when, 0).position(Body::Sun)
}

fn declination(position: DVec3) -> f64 {
    (position.z / position.length()).asin().to_degrees()
}

#[test]
fn earth_sun_distance_follows_the_year() {
    let perihelion = sun(instant(2026, 1, 3, 17, 0)).length() / ASTRONOMICAL_UNIT_M;
    let aphelion = sun(instant(2026, 7, 6, 17, 0)).length() / ASTRONOMICAL_UNIT_M;
    assert!((perihelion - 0.9833).abs() < 2e-4, "{perihelion}");
    assert!((aphelion - 1.0166).abs() < 2e-4, "{aphelion}");
}

#[test]
fn sun_declination_matches_solstices_and_equinoxes() {
    let cases = [
        (instant(2026, 3, 20, 14, 46), 0.0),
        (instant(2026, 6, 21, 8, 25), 23.436),
        (instant(2026, 9, 23, 0, 5), 0.0),
        (instant(2026, 12, 21, 20, 50), -23.436),
    ];
    for (when, expected) in cases {
        let actual = declination(sun(when));
        assert!((actual - expected).abs() < 0.02, "{actual} vs {expected}");
    }
}

#[test]
fn sun_is_over_greenwich_near_noon() {
    let position = Geodetic::from_ecef(sun(instant(2026, 4, 15, 12, 0)));
    assert!(
        position.longitude_deg.abs() < 0.2,
        "{}",
        position.longitude_deg
    );
    let evening = Geodetic::from_ecef(sun(instant(2026, 4, 15, 18, 0)));
    assert!((evening.longitude_deg + 90.0).abs() < 0.2);
}

#[test]
fn moon_matches_meeus_example() {
    let when = instant(1992, 4, 12, 0, 0);
    let moon = moon_ecliptic_of_date(when.centuries_since_j2000());
    let longitude = moon.y.atan2(moon.x).to_degrees();
    assert!((longitude - 133.1627).abs() < 0.4, "{longitude}");
    assert!((declination(moon) + 3.2291).abs() < 0.3);
    assert!((moon.length() - 368_409_700.0).abs() < 1_500_000.0);
}

#[test]
fn planets_stay_within_their_orbits() {
    let system = SolarSystem::at(instant(2026, 12, 24, 0, 0), 64);
    let sun = system.position(Body::Sun);
    let ranges = [
        (Body::Mercury, 0.307, 0.467),
        (Body::Venus, 0.718, 0.729),
        (Body::Mars, 1.381, 1.667),
        (Body::Jupiter, 4.95, 5.46),
        (Body::Saturn, 9.0, 10.1),
        (Body::Uranus, 18.2, 20.1),
        (Body::Neptune, 29.8, 30.4),
    ];
    for (body, min, max) in ranges {
        let distance = (system.position(body) - sun).length() / ASTRONOMICAL_UNIT_M;
        assert!((min..=max).contains(&distance), "{body:?} {distance}");
    }
    for (body, points) in system
        .orbits
        .iter()
        .filter(|(b, _)| !matches!(b, Body::Earth | Body::Moon))
    {
        assert!((points[0] - system.position(*body)).length() < 1.0);
    }
}

#[test]
fn moon_orbit_passes_through_the_moon() {
    let system = SolarSystem::at(instant(2026, 12, 24, 0, 0), 64);
    let (_, points) = system
        .orbits
        .iter()
        .find(|(body, _)| *body == Body::Moon)
        .unwrap();
    assert!((points[32] - system.position(Body::Moon)).length() < 1.0);
    assert!((points[0] - points[64]).length() < 1.0);
}

#[test]
fn moon_phases_match_the_usno_table() {
    use MoonPhase::*;
    let published = [
        (instant(2026, 1, 3, 10, 3), Full, 180.0),
        (instant(2026, 1, 10, 15, 48), LastQuarter, 270.0),
        (instant(2026, 1, 18, 19, 52), New, 0.0),
        (instant(2026, 1, 26, 4, 47), FirstQuarter, 90.0),
        (instant(2026, 8, 6, 2, 21), LastQuarter, 270.0),
        (instant(2026, 8, 12, 17, 37), New, 0.0),
        (instant(2026, 8, 20, 2, 46), FirstQuarter, 90.0),
        (instant(2026, 8, 28, 4, 18), Full, 180.0),
        (instant(2026, 12, 17, 5, 42), FirstQuarter, 90.0),
        (instant(2026, 12, 24, 1, 28), Full, 180.0),
        (instant(2026, 12, 30, 18, 59), LastQuarter, 270.0),
        (instant(2027, 1, 7, 20, 24), New, 0.0),
    ];
    for (when, phase, elongation) in published {
        let system = SolarSystem::at(when, 0);
        assert_eq!(system.moon_phase(), phase);
        let error = (system.moon_elongation_deg() - elongation + 180.0).rem_euclid(360.0) - 180.0;
        assert!(error.abs() < 0.4, "{phase:?} {error}");
        let expected = match phase {
            New => 0.0,
            Full => 1.0,
            _ => 0.5,
        };
        assert!((system.moon_illuminated_fraction() - expected).abs() < 0.01);
    }
    let between = SolarSystem::at(instant(2026, 8, 24, 0, 0), 0);
    assert_eq!(between.moon_phase(), WaxingGibbous);
}

#[test]
fn local_solar_hour_follows_longitude() {
    let system = SolarSystem::at(instant(2026, 4, 15, 12, 0), 0);
    assert!((system.local_solar_hour(0.0) - 12.0).abs() < 0.02);
    assert!((system.local_solar_hour(-45.0) - 9.0).abs() < 0.02);
    assert!((system.local_solar_hour(-180.0) - system.local_solar_hour(180.0)).abs() < 1e-9);
}

#[test]
fn poles_point_to_the_right_side() {
    let system = SolarSystem::at(instant(2026, 12, 24, 0, 0), 0);
    let tilt = system.ecliptic_north.angle_between(DVec3::Z).to_degrees();
    assert!((tilt - 23.436).abs() < 0.01, "{tilt}");
    let saturn_tilt = system
        .saturn_pole
        .angle_between(system.ecliptic_north)
        .to_degrees();
    assert!((saturn_tilt - 28.05).abs() < 0.3, "{saturn_tilt}");
    assert!(system.position(Body::Sun).dot(system.ecliptic_north).abs() < 1.0e8);
}

#[test]
fn sidereal_angle_at_j2000() {
    let angle = greenwich_sidereal_angle(instant(2000, 1, 1, 12, 0)).to_degrees();
    assert!((angle - 280.460_618_37).abs() < 1e-6);
}
