use super::forcing::{MeanLongitudes, NodalCorrections, inferred_terms, major_terms};
use super::*;
use crate::data_file::DataError;
use crate::data_file::tests::{Folder, deflate, real_data};
use crate::tide::{EquilibriumTide, TideModel};
use crate::time::CivilTime;
use crate::time::Instant;

const CELLS: usize = 4;
const SAMPLES: usize = CELLS + 1;
const COUNT: usize = SAMPLES * SAMPLES;

type Reference = [(f64, f64); CONSTITUENT_COUNT + INFERRED_COUNT];

fn instant(year: i64, month: u32, day: u32, hour: u32, minute: u32) -> Instant {
    Instant::from_civil(CivilTime {
        year,
        month,
        day,
        hour,
        minute,
    })
}

fn metadata(constituents: &[&str]) -> Vec<u8> {
    format!(
        r#"{{"source":"EOT20","attribution":"a","license":"CC BY 4.0",
        "data_timestamp":"2021-06-25T00:00:00Z","constituents":{constituents:?},
        "scale_m":0.001,"cells_per_degree":1,"tile_cells":{CELLS},
        "encoding":"zlib(u8 distance_km, delta-i16le components)","absent_distance":255}}"#
    )
    .into_bytes()
}

fn tile(distance: [u8; COUNT], component: impl Fn(usize, usize) -> i16) -> Vec<u8> {
    let mut raw = distance.to_vec();
    for plane in 0..2 * CONSTITUENT_COUNT {
        let mut previous = 0_i16;
        for cell in 0..COUNT {
            let value = component(plane, cell);
            raw.extend(value.wrapping_sub(previous).to_le_bytes());
            previous = value;
        }
    }
    deflate(&raw)
}

fn published_atlas() -> TideAtlas {
    TideAtlas::open(&real_data().join("tides"))
        .unwrap()
        .expect("data/tides ausente")
}

#[test]
fn astronomy_matches_the_schureman_reference_of_pytmd() {
    let references: [(Instant, Reference); 2] = [
        (
            instant(1959, 3, 14, 6, 20),
            [
                (0.3636, 0.9708),
                (0.832, 0.0641),
                (-0.8862, 0.0203),
                (-0.7524, 0.0409),
                (0.2147, 1.0142),
                (-0.9825, 0.4355),
                (-0.1347, 0.624),
                (-1.124, -0.0843),
                (-0.29, -0.9953),
                (-0.1701, -0.7957),
                (0.9708, 0.2397),
                (0.2291, 0.7807),
                (-0.9848, -0.1736),
                (0.9525, -0.3047),
                (-0.5166, 0.8562),
                (0.8551, -0.5861),
                (-0.8965, 0.5205),
                (-1.0305, -0.1125),
                (0.3029, 1.0157),
            ],
        ),
        (
            instant(2003, 11, 30, 23, 40),
            [
                (0.9749, -0.0464),
                (0.6114, 0.9425),
                (0.9209, -0.5677),
                (-0.5325, 1.0861),
                (-0.976, 0.0059),
                (0.9525, -0.0115),
                (0.4921, -1.2168),
                (-0.019, 0.9151),
                (0.0261, 0.9757),
                (-0.9405, -0.63),
                (0.9633, 0.2683),
                (-0.6104, 0.9534),
                (0.9848, -0.1736),
                (-0.7532, 0.6578),
                (0.9166, 0.3999),
                (0.9583, 0.1853),
                (-0.2051, 0.9542),
                (0.2166, 0.9517),
                (0.3035, 1.0947),
            ],
        ),
    ];
    for (when, reference) in references {
        let longitudes = MeanLongitudes::at(when);
        let nodal = NodalCorrections::at(&longitudes);
        let terms = major_terms(&longitudes, &nodal)
            .into_iter()
            .chain(inferred_terms(&longitudes, &nodal));
        for (index, (term, (cos, sin))) in terms.zip(reference).enumerate() {
            let (own_sin, own_cos) = term.components();
            assert!(
                (own_cos - cos).abs() < 0.001 && (own_sin - sin).abs() < 0.001,
                "{index}: {own_cos} {own_sin}, {cos} {sin}"
            );
        }
    }
}

#[test]
fn inferred_waves_follow_the_neighbouring_major_waves() {
    let when = instant(2026, 12, 24, 12, 0);
    let longitudes = MeanLongitudes::at(when);
    let nodal = NodalCorrections::at(&longitudes);
    let own = &major_terms(&longitudes, &nodal)[M2].components();
    let added: f64 = inferred_terms(&longitudes, &nodal)
        .iter()
        .zip(INFERRED_WEIGHTS)
        .map(|(term, weights)| weights[2] * term.components().1)
        .sum();
    let forcing = TidalForcing::at(when);
    assert!((forcing.cosine[M2] - own.1 - added).abs() < 1e-12);
    assert!(added != 0.0);
}

#[test]
fn interpolates_components_and_ignores_cells_without_tide() {
    let folder = Folder::new();
    folder.write("metadata.json", &metadata(&CONSTITUENTS));
    let mut distance = [0; COUNT];
    distance[1] = 255;
    distance[SAMPLES + 1] = 40;
    for cell in [3, 4, SAMPLES + 3, SAMPLES + 4] {
        distance[cell] = 255;
    }
    let component = |plane: usize, cell: usize| match plane {
        8 => 1000 * (cell / SAMPLES) as i16 + 100 * (cell % SAMPLES) as i16,
        9 => -30_000,
        _ => 0,
    };
    folder.write("0/0.bin", &tile(distance, component));
    let atlas = TideAtlas::open(&folder.0).unwrap().unwrap();

    let open_sea = atlas.place(87.5, -179.75).unwrap();
    assert!((open_sea.in_phase_m[M2] - 2.525).abs() < 1e-9);
    assert_eq!(open_sea.quadrature_m[M2], -30.0);
    assert_eq!(open_sea.model_distance_km, 0.0);

    let shore = atlas.place(89.5, -179.5).unwrap();
    let expected = (0.0 + 1.0 + 1.1) / 3.0;
    assert!((shore.in_phase_m[M2] - expected).abs() < 1e-9);
    assert!((shore.model_distance_km - 40.0 / 3.0).abs() < 1e-9);

    assert!(atlas.place(89.5, -176.5).is_none());
    assert!(atlas.place(0.0, 0.0).is_none());
    assert_eq!(atlas.place(87.5, 180.25), atlas.place(87.5, -179.75));
    assert!(atlas.place(-90.0, 180.0).is_none());
}

#[test]
fn falls_back_to_the_equilibrium_tide_without_data() {
    let folder = Folder::new();
    assert!(TideAtlas::open(&folder.0).unwrap().is_none());
    folder.write("metadata.json", &metadata(&CONSTITUENTS));
    folder.write("22/22.bin", b"lixo");
    let atlas = TideAtlas::open(&folder.0).unwrap().unwrap();
    let when = instant(2026, 8, 12, 3, 0);
    for (latitude, longitude) in [(0.5, -91.5), (0.0, 0.0)] {
        assert!(atlas.place(latitude, longitude).is_none());
        assert_eq!(
            atlas.height_m(latitude, longitude, when),
            EquilibriumTide.height_m(latitude, longitude, when)
        );
    }
}

#[test]
fn rejects_metadata_of_another_format() {
    let folder = Folder::new();
    folder.write("metadata.json", &metadata(&["M2", "S2"]));
    assert!(matches!(
        TideAtlas::open(&folder.0),
        Err(DataError::InvalidMetadata { .. })
    ));
}

struct Port {
    name: &'static str,
    latitude: f64,
    longitude: f64,
    utc_offset_hours: i32,
    height_tolerance_m: f64,
    time_tolerance_minutes: i32,
    extremes: [(u32, u32, u32, u32, f64); 8],
}

const RECIFE_TABLE_MEAN_LEVEL_M: f64 = 1.28;
const PORTS: [Port; 3] = [
    Port {
        name: "Recife, Marinha do Brasil (DHN), Tábuas das Marés 2026, carta 902",
        latitude: -8.056_67,
        longitude: -34.868_33,
        utc_offset_hours: -3,
        height_tolerance_m: 0.12,
        time_tolerance_minutes: 25,
        extremes: [
            (3, 20, 4, 44, 2.45 - RECIFE_TABLE_MEAN_LEVEL_M),
            (3, 20, 10, 47, 0.08 - RECIFE_TABLE_MEAN_LEVEL_M),
            (3, 20, 17, 1, 2.57 - RECIFE_TABLE_MEAN_LEVEL_M),
            (3, 20, 23, 12, 0.10 - RECIFE_TABLE_MEAN_LEVEL_M),
            (6, 8, 3, 12, 0.81 - RECIFE_TABLE_MEAN_LEVEL_M),
            (6, 8, 9, 32, 1.90 - RECIFE_TABLE_MEAN_LEVEL_M),
            (12, 24, 3, 53, 2.37 - RECIFE_TABLE_MEAN_LEVEL_M),
            (12, 24, 10, 2, 0.27 - RECIFE_TABLE_MEAN_LEVEL_M),
        ],
    },
    Port {
        name: "Honolulu, NOAA CO-OPS 1612340, 2026",
        latitude: 21.303_333,
        longitude: -157.864_53,
        utc_offset_hours: 0,
        height_tolerance_m: 0.12,
        time_tolerance_minutes: 75,
        extremes: [
            (3, 20, 2, 49, 0.246),
            (3, 20, 9, 1, -0.237),
            (3, 20, 14, 42, 0.142),
            (3, 20, 20, 48, -0.338),
            (8, 13, 2, 12, 0.505),
            (8, 13, 9, 5, -0.213),
            (8, 13, 14, 30, 0.116),
            (8, 13, 19, 58, -0.232),
        ],
    },
    Port {
        name: "Boston, NOAA CO-OPS 8443970, 2026",
        latitude: 42.353_89,
        longitude: -71.050_28,
        utc_offset_hours: 0,
        height_tolerance_m: 0.25,
        time_tolerance_minutes: 20,
        extremes: [
            (3, 20, 4, 33, 1.659),
            (3, 20, 10, 48, -1.874),
            (3, 20, 16, 58, 1.620),
            (3, 20, 23, 6, -1.772),
            (8, 13, 3, 43, 1.887),
            (8, 13, 10, 7, -1.852),
            (8, 13, 16, 21, 1.539),
            (8, 13, 22, 21, -1.646),
        ],
    },
];

#[test]
#[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
fn real_atlas_matches_official_tide_tables() {
    let atlas = published_atlas();
    for port in PORTS {
        let place = atlas.place(port.latitude, port.longitude).unwrap();
        println!("{}, {:.0} km", port.name, place.model_distance_km);
        for (month, day, hour, minute, expected) in port.extremes {
            let official = instant(2026, month, day, hour, minute)
                .plus_seconds(f64::from(-3600 * port.utc_offset_hours));
            let (minutes, height) = (-90_i32..=90)
                .map(|minutes| {
                    let when = official.plus_seconds(f64::from(60 * minutes));
                    (minutes, place.height_m(&TidalForcing::at(when)))
                })
                .max_by(|a, b| (a.1 * expected).total_cmp(&(b.1 * expected)))
                .unwrap();
            println!("{month:02}-{day:02} {expected:+.2} m: {height:+.2} m, {minutes:+} min");
            assert!((height - expected).abs() < port.height_tolerance_m);
            assert!(minutes.abs() < port.time_tolerance_minutes);
        }
    }
}

#[test]
#[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
fn real_lowest_tides_of_a_nodal_cycle_stay_above_one_and_a_half_metres_down() {
    let atlas = published_atlas();
    let start = instant(2020, 1, 1, 0, 0);
    let forcings: Vec<_> = (0..19 * 366 * 96)
        .map(|step| TidalForcing::at(start.plus_seconds(f64::from(step) * 900.0)))
        .collect();
    for (name, latitude, longitude) in [
        ("Recife", -8.056_67, -34.868_33),
        ("Fernando de Noronha", -3.833, -32.4),
    ] {
        let place = atlas.place(latitude, longitude).unwrap();
        let heights = || forcings.iter().map(|forcing| place.height_m(forcing));
        let (lowest, highest) = (
            heights().fold(f64::MAX, f64::min),
            heights().fold(f64::MIN, f64::max),
        );
        println!("{name}: {lowest:.2} m a {highest:+.2} m");
        assert!(lowest > -1.5 && lowest < -1.1, "{name}: {lowest}");
    }
}
