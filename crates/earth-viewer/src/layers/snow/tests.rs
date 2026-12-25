use earth_core::geodesy::Geodetic;
use glam::DVec3;

use super::cube::*;
use super::field::*;
use super::*;

const SIZE: (usize, usize) = (1440, 721);

fn face_and_texel(direction: DVec3) -> (usize, usize) {
    (0..6)
        .flat_map(|face| (0..FACE_SIDE * FACE_SIDE).map(move |texel| (face, texel)))
        .max_by(|a, b| {
            let along = |(face, texel): (usize, usize)| {
                cube_direction(face, texel % FACE_SIDE, texel / FACE_SIDE)
                    .normalize()
                    .dot(direction)
            };
            along(*a).total_cmp(&along(*b))
        })
        .unwrap()
}

fn texel_at(faces: &[Texel], latitude: f64, longitude: f64) -> Texel {
    let (face, texel) = face_and_texel(Geodetic::new(latitude, longitude, 0.0).up());
    faces[face * (faces.len() / 6) + texel]
}

#[test]
fn the_coast_takes_the_value_of_the_nearest_known_cells() {
    let values = extended_past_the_coast(SIZE, |column, row| {
        (column < 720).then_some(if row < 360 { 1.0 } else { 0.0 })
    });
    assert_eq!(values[100 * 1440 + 722], 1.0);
    assert_eq!(values[600 * 1440 + 722], 0.0);
    assert_eq!(values[300 * 1440 + 900], 0.0);
}

#[test]
fn every_place_reads_its_own_cell_of_the_cube() {
    let on_land: Vec<f32> = (0..SIZE.0 * SIZE.1)
        .map(|index| (index / SIZE.0) as f32 / 720.0)
        .collect();
    let at_sea: Vec<f32> = (0..SIZE.0 * SIZE.1)
        .map(|index| ((index % SIZE.0) as f32 / 1440.0 * std::f32::consts::TAU).cos() / 2.0 + 0.5)
        .collect();
    let faces = cube_faces(SIZE, &on_land, &at_sea);
    assert_eq!(faces.len(), 6 * (FACE_SIDE * FACE_SIDE * 4 - 1) / 3);
    for (latitude, longitude) in [
        (-8.05, -34.9),
        (71.0, -40.0),
        (46.0, 8.0),
        (-89.0, 12.0),
        (0.0, 179.9),
    ] {
        let [land, sea] = texel_at(&faces, latitude, longitude);
        let row = (90.0 - latitude) / 180.0 * 255.0;
        let wave = (((longitude + 180.0_f64).to_radians()).cos() / 2.0 + 0.5) * 255.0;
        assert!(
            (f64::from(land) - row).abs() < 1.0,
            "{latitude} {land} {row}"
        );
        assert!(
            (f64::from(sea) - wave).abs() < 2.5 || latitude < -88.0,
            "{longitude} {sea} {wave}"
        );
    }
}

#[test]
fn distance_to_the_nearest_ice_never_overestimates() {
    let ice = (200 * SIZE.0) + 300;
    let empty = vec![0.0; SIZE.0 * SIZE.1];
    let mut at_sea = empty.clone();
    at_sea[ice] = 0.5;
    let nearest = degrees_to_nearest(SIZE, &empty, &at_sea);
    let place = Geodetic::new(90.0 - 200.0 / 4.0, 300.0 / 4.0 - 180.0, 0.0).up();
    for (latitude, longitude) in [(40.0, -105.0), (0.0, 0.0), (-89.0, 50.0), (38.0, 179.9)] {
        let eye = Geodetic::new(latitude, longitude, 0.0);
        let exact = eye.up().dot(place).clamp(-1.0, 1.0).acos().to_degrees();
        let column = ((longitude + 180.0) / BLOCK_DEG) as usize;
        let row = ((90.0 - latitude) / BLOCK_DEG) as usize;
        let found = nearest[row * BLOCK_COLUMNS + column] - BLOCK_DIAGONAL_DEG;
        assert!(found <= exact && found > exact - 9.0, "{found} {exact}");
    }
}

#[test]
fn data_older_than_three_days_is_not_current() {
    let valid = parse_time("2026-12-24T12:00:00Z").unwrap();
    assert!(is_current(valid, valid.plus_seconds(3.0 * 86_400.0)));
    assert!(!is_current(
        valid,
        valid.plus_seconds(3.0 * 86_400.0 + 60.0)
    ));
    assert!(!is_current(valid, valid.plus_seconds(-4.0 * 86_400.0)));
    assert_eq!(parse_time("ontem"), None);
}

#[test]
#[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
fn real_snow_covers_the_cold_places_only() {
    let data = std::env::var_os("EARTH_DATA").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        Into::into,
    );
    let field = SnowField::open(&data.join("weather/current"))
        .unwrap()
        .unwrap();
    let at = |latitude, longitude| texel_at(&field.faces, latitude, longitude);
    assert_eq!(at(-8.05, -34.9), [0, 0]);
    assert_eq!(at(-3.85, -32.42), [0, 0]);
    assert!(at(72.0, -40.0)[0] > 250);
    assert!(at(-85.0, 0.0)[0] > 250);
    assert!(at(88.0, 0.0)[1] > 200);
    let sees = |latitude, longitude, height| {
        field.is_in_sight(Geodetic::new(latitude, longitude, height), 1.0)
    };
    assert!(!sees(-8.05, -34.9, 2_500.0));
    assert!(!sees(-3.85, -32.42, 5_000.0));
    assert!(sees(46.0, 8.0, 100.0));
    assert!(sees(45.0, 12.0, 10_000.0));
    assert!(sees(-8.05, -34.9, 2.0e7));
    assert!(field.ice_attribution.contains("OSI SAF"));
    assert!(field.fallback_attribution.contains("GFS"));
}
