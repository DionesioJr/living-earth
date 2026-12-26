use std::path::PathBuf;

use earth_core::weather::clouds::{Column, Layer};
use glam::{DVec3, Vec4};

use super::gpu;
use super::history::{Camera, Motion};

use super::maps::texel;
use super::patterns;
use super::shadow_pass::Anchor;
use super::status::describe;
use super::uniform::phases;
use super::*;

fn covered(channel: impl Iterator<Item = f64>, cover: f64) -> f64 {
    let (mut inside, mut total) = (0_usize, 0_usize);
    for value in channel {
        total += 1;
        inside += usize::from(value > 1.0 - cover);
    }
    inside as f64 / total as f64
}

fn quantile_sum(first: f64, second: f64, weight: f64) -> f64 {
    let sum = first * (1.0 - weight) + second * weight;
    let small = weight.min(1.0 - weight).max(0.001);
    let large = 1.0 - small;
    if sum < small {
        sum * sum / (2.0 * small * large)
    } else if sum > large {
        1.0 - (1.0 - sum) * (1.0 - sum) / (2.0 * small * large)
    } else {
        (sum - small * 0.5) / large
    }
}

#[test]
fn each_layer_pattern_covers_the_percent_of_the_data() {
    const SIDE: usize = 256;
    let placement = patterns::placement(SIDE);
    let sheets = patterns::sheets(SIDE);
    let value = |texels: &[[u8; 4]], channel: usize, index: usize| {
        (f64::from(texels[index][channel]) + 0.5) / 256.0
    };
    let types = [
        ("cúmulos", &placement, 0),
        ("estratocúmulos", &placement, 1),
        ("altocúmulos", &placement, 2),
        ("cirros", &placement, 3),
        ("estratos", &sheets, 0),
        ("cirrocúmulos", &sheets, 1),
        ("mesoescala", &sheets, 2),
    ];
    for (name, texels, channel) in types {
        for cover in [0.1, 0.35, 0.8] {
            let fraction = covered((0..SIDE * SIDE).map(|i| value(texels, channel, i)), cover);
            assert!((fraction - cover).abs() < 0.01, "{name} {fraction} {cover}");
            let mixed = (0..SIDE * SIDE).map(|i| {
                let meso = (i * 7919 + 13) % (SIDE * SIDE);
                quantile_sum(value(texels, channel, i), value(&sheets, 2, meso), 0.3)
            });
            let fraction = covered(mixed, cover);
            assert!(
                (fraction - cover).abs() < 0.03,
                "{name} mista {fraction} {cover}"
            );
        }
    }
}

#[test]
fn movement_is_continuous_and_follows_the_clock() {
    let period = 2_400.0;
    let mut before = phases(-0.5, period);
    for step in 0..10_000 {
        let now = phases(f64::from(step), period);
        assert!((now[0].weight + now[1].weight - 1.0).abs() < 1e-9);
        for (old, new) in before.iter().zip(now) {
            if old.cycle != new.cycle {
                assert!(old.weight < 0.01 && new.weight < 0.01);
            } else {
                let advanced = new.elapsed_s - old.elapsed_s;
                assert!(advanced > 0.0 && advanced < 1.6, "{advanced}");
            }
        }
        before = now;
    }
    assert_eq!(phases(1234.0, period), phases(1234.0, period));
}

#[test]
fn texels_keep_heights_and_covers() {
    let layer = |cover, base_m, top_m, form| Layer {
        cover,
        base_m,
        top_m,
        form,
    };
    let sky = Column {
        low: layer(0.5, 800.0, 2_000.0, 2.0 / 3.0),
        middle: layer(0.0, 4_800.0, 5_200.0, 0.0),
        high: layer(1.0, 11_520.0, 12_000.0, 1.0),
        darkness: 0.0,
    };
    let [cover, shape, form] = texel(&sky);
    assert_eq!(cover, [128, 0, 255, 170]);
    assert_eq!(shape, [50, 19, 150, 25]);
    assert_eq!(form[0], 180);
    let text = describe(&sky);
    assert!(
        text.contains("baixas 50% cúmulos de 0,8 a 2,0 km"),
        "{text}"
    );
    assert!(text.contains("médias nenhuma"), "{text}");
    assert!(text.contains("altas 100% cirrostratos a 11,5 km"), "{text}");
}

#[test]
fn lower_quality_reduces_detail_and_complete_is_the_default() {
    assert_eq!(CloudDetail::default(), CloudDetail::Complete);
    assert_eq!(CloudDetail::Complete.within(1.0), CloudDetail::Complete);
    assert_eq!(CloudDetail::Complete.within(0.5), CloudDetail::Normal);
    assert_eq!(CloudDetail::Normal.within(0.4), CloudDetail::Simple);
    let shrink = |detail| uniform::quality(detail).w;
    assert!(shrink(CloudDetail::Simple) > shrink(CloudDetail::Complete));
}

#[test]
fn still_camera_accumulates_and_a_jump_forgets() {
    let camera = Camera {
        eye: DVec3::new(6_378_137.0, 0.0, 0.0),
        view: [Vec4::new(0.0, 1.0, 0.0, 0.7); 3],
        seconds: 100.0,
        look: 2,
    };
    assert_eq!(camera.motion_since(None), Motion::Lost);
    assert_eq!(camera.motion_since(Some(&camera)), Motion::Still);
    let walked = Camera {
        eye: camera.eye + DVec3::new(0.0, 2.0, 0.0),
        ..camera
    };
    assert_eq!(walked.motion_since(Some(&camera)), Motion::Moving);
    let turned = Camera {
        view: [Vec4::new(0.1, 1.0, 0.0, 0.7); 3],
        ..camera
    };
    assert_eq!(turned.motion_since(Some(&camera)), Motion::Moving);
    let jumped = Camera {
        seconds: 4_000.0,
        ..camera
    };
    assert_eq!(jumped.motion_since(Some(&camera)), Motion::Lost);
}

#[test]
fn shadow_map_is_reused_near_where_it_was_made() {
    let eye = DVec3::new(6_378_137.0, 0.0, 0.0);
    let made = Anchor {
        eye,
        seconds: 0.0,
        wind_m_s: DVec3::ZERO,
        sun: DVec3::X,
        exaggeration: 1.0,
        shade: uniform::shade(eye, DVec3::X, true, 0.0),
    };
    let moved = |metres: f64| Anchor {
        eye: eye + DVec3::Y * metres,
        ..made
    };
    assert!(made.still_holds(&moved(100.0)) && !made.is_lost(&moved(100.0)));
    assert!(!made.still_holds(&moved(2_000.0)) && !made.is_lost(&moved(2_000.0)));
    assert!(made.is_lost(&moved(100_000.0)));
}

#[test]
fn blue_noise_spreads_every_level_evenly() {
    let (side, texels) = gpu::decode_blue_noise();
    assert_eq!((side, texels.len()), (64, 64 * 64));
    let mean = texels.iter().map(|t| f64::from(t[0])).sum::<f64>() / texels.len() as f64;
    assert!((mean - 127.5).abs() < 1.0, "{mean}");
}

#[test]
#[ignore = "lê a previsão salva em EARTH_DATA"]
fn saved_forecast_describes_the_sky_of_recife() {
    let data = PathBuf::from(std::env::var("EARTH_DATA").unwrap());
    let folder = data.join("weather/clouds");
    if !folder.join("metadata.json").is_file() {
        return;
    }
    let forecast = CloudForecast::open(&folder).unwrap();
    let (text, is_warning) = status::text(&forecast, forecast.first_time(), -8.06, -34.87);
    assert!(!is_warning && text.contains("baixas"), "{text}");
}
