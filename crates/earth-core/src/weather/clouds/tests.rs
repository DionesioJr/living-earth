use std::io::Write;
use std::path::PathBuf;

use flate2::Compression;
use flate2::write::ZlibEncoder;

use super::*;

fn at(day: u32, hour: u32) -> Instant {
    Instant::from_civil(CivilTime {
        year: 2026,
        month: 12,
        day,
        hour,
        minute: 0,
    })
}

fn forecast(name: &str, low_covers: &[u8]) -> (CloudForecast, PathBuf) {
    let folder = std::env::temp_dir().join(format!("earth-sky-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut steps = Vec::new();
    for (index, cover) in low_covers.iter().enumerate() {
        let mut raw = vec![255_u8; KEYS.len() * 4];
        raw[..4].fill(*cover);
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&raw).unwrap();
        std::fs::write(
            folder.join(format!("{index}.bin")),
            encoder.finish().unwrap(),
        )
        .unwrap();
        steps.push(format!(
            r#"{{"file":"{index}.bin","valid_time":"2026-12-24T{:02}:00:00Z"}}"#,
            12 + 3 * index
        ));
    }
    let fields: Vec<String> = KEYS
        .iter()
        .map(|(_, key)| {
            format!(r#"{{"name":"{key}","width":2,"height":2,"scale":1.0,"offset":0.0}}"#)
        })
        .collect();
    let metadata = format!(
        r#"{{"attribution":"NOAA","encoding":"zlib-u8","missing_value":255,"steps":[{}],"fields":[{}]}}"#,
        steps.join(","),
        fields.join(",")
    );
    std::fs::write(folder.join("metadata.json"), metadata).unwrap();
    let forecast = CloudForecast::open(&folder).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    (forecast, folder)
}

#[test]
fn covers_are_interpolated_between_forecast_hours() {
    let (forecast, _) = forecast("hours", &[20, 80]);
    let cover = |now| {
        let moment = forecast.moment(now).unwrap();
        forecast.column(moment, 0.0, 0.0).low.cover
    };
    assert!((cover(at(24, 12)) - 0.2).abs() < 1e-9);
    assert!((cover(at(24, 13)) - 0.4).abs() < 1e-9);
    assert!((cover(at(24, 15)) - 0.8).abs() < 1e-9);
}

#[test]
fn nearest_hour_is_used_only_close_to_the_forecast() {
    let (forecast, _) = forecast("margin", &[20, 80]);
    assert_eq!(
        forecast.moment(at(24, 9)),
        Some(Moment {
            first: 0,
            second: 0,
            part: 0.0
        })
    );
    assert!(forecast.moment(at(24, 18)).is_some());
    assert!(forecast.moment(at(24, 8)).is_none());
    assert!(forecast.moment(at(24, 19)).is_none());
}

#[test]
fn types_follow_the_data() {
    let low = |cover, cape, rain_mm_h, convective_top_m| {
        column(&Sounding {
            low_cover: cover,
            cape,
            lifted_index: if cape > 300.0 { -3.0 } else { 4.0 },
            rain_mm_h,
            convective_top_m,
            ..Sounding::default()
        })
        .low_genus()
    };
    assert_eq!(low(0.15, 20.0, 0.0, None), Genus::Cumulus);
    assert_eq!(low(0.7, 0.0, 0.0, None), Genus::Stratocumulus);
    assert_eq!(low(0.88, 800.0, 0.0, None), Genus::Stratocumulus);
    assert_eq!(low(1.0, 0.0, 0.0, None), Genus::Stratus);
    assert_eq!(low(0.6, 2000.0, 9.0, Some(12_000.0)), Genus::Cumulonimbus);
    let upper = |middle, high, cape| {
        let sky = column(&Sounding {
            middle_cover: middle,
            high_cover: high,
            cape,
            lifted_index: 4.0,
            ..Sounding::default()
        });
        (sky.middle_genus(), sky.high_genus())
    };
    assert_eq!(upper(0.3, 0.2, 0.0), (Genus::Altocumulus, Genus::Cirrus));
    assert_eq!(
        upper(1.0, 1.0, 0.0),
        (Genus::Altostratus, Genus::Cirrostratus)
    );
    assert_eq!(upper(0.3, 0.55, 800.0).1, Genus::Cirrocumulus);
}

#[test]
fn layers_are_stacked_and_towers_are_tall() {
    let storm = column(&Sounding {
        low_cover: 0.8,
        cape: 2500.0,
        lifted_index: -5.0,
        rain_mm_h: 20.0,
        convective_top_m: Some(13_000.0),
        ceiling_m: Some(600.0),
        ..Sounding::default()
    });
    assert!(storm.low.top_m - storm.low.base_m > 6_000.0);
    assert!(storm.darkness > 0.9);
    let calm = column(&Sounding {
        low_cover: 0.3,
        middle_cover: 0.3,
        high_cover: 0.3,
        ..Sounding::default()
    });
    assert!(calm.low.top_m < calm.middle.base_m && calm.middle.top_m < calm.high.base_m);
}

#[test]
fn scattered_cumulus_stay_shallow() {
    let depth = |cover| {
        let low = column(&Sounding {
            low_cover: cover,
            cape: 1500.0,
            convective_top_m: Some(9_000.0),
            ..Sounding::default()
        })
        .low;
        low.top_m - low.base_m
    };
    assert!(depth(0.09) < 800.0);
    assert!(depth(0.5) > 1_500.0);
}
