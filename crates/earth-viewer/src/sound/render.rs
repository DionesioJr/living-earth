use std::path::PathBuf;

use earth_core::soundscape::{Layer, Mix, Scene, mix};
use kira::Frame;

use super::library;
use super::sensing::Sensor;
use super::worker::decibels;
use super::{Listener, SoundSettings};

const RATE: usize = 44_100;
const SECONDS: usize = 20;

struct Place {
    name: &'static str,
    listener: Listener,
    rain_mm_h: Option<f64>,
}

fn place(
    name: &'static str,
    (latitude_deg, longitude_deg): (f64, f64),
    height_m: f64,
    sun_elevation_deg: f64,
) -> Place {
    Place {
        name,
        listener: Listener {
            latitude_deg,
            longitude_deg,
            altitude_m: height_m,
            height_above_ground_m: height_m,
            is_underwater: false,
            sun_elevation_deg,
        },
        rain_mm_h: None,
    }
}

fn places() -> [Place; 6] {
    [
        place("beach_day", (-8.1270, -34.8976), 2.0, 45.0),
        place("forest_night", (-8.0085, -34.9455), 2.0, -35.0),
        place("avenue_day", (-8.0525, -34.8955), 2.0, 45.0),
        place("five_km_up", (-8.0600, -34.8900), 5_000.0, 45.0),
        place("space", (-8.0600, -34.8900), 400_000.0, 45.0),
        Place {
            rain_mm_h: Some(9.0),
            ..place("rain", (-8.0630, -34.8715), 2.0, 45.0)
        },
    ]
}

fn render(recordings: &[Vec<Frame>], mix: &Mix, volume: f32) -> Vec<Frame> {
    let mut output = vec![Frame::ZERO; SECONDS * RATE];
    for (layer, frames) in Layer::ALL.into_iter().zip(recordings) {
        let amplitude = decibels(mix.gain(layer) * volume).as_amplitude();
        if amplitude == 0.0 {
            continue;
        }
        for (sample, frame) in output.iter_mut().zip(frames.iter().cycle()) {
            sample.left += frame.left * amplitude;
            sample.right += frame.right * amplitude;
        }
    }
    output
}

fn wave(frames: &[Frame]) -> Vec<u8> {
    let data_bytes = (frames.len() * 4) as u32;
    let mut file = Vec::with_capacity(44 + data_bytes as usize);
    file.extend(b"RIFF");
    file.extend((36 + data_bytes).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend([1_u16, 2].map(u16::to_le_bytes).concat());
    file.extend((RATE as u32).to_le_bytes());
    file.extend((RATE as u32 * 4).to_le_bytes());
    file.extend([4_u16, 16].map(u16::to_le_bytes).concat());
    file.extend(b"data");
    file.extend(data_bytes.to_le_bytes());
    for sample in frames.iter().flat_map(|frame| [frame.left, frame.right]) {
        let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
        file.extend(value.to_le_bytes());
    }
    file
}

fn recordings() -> Vec<Vec<Frame>> {
    Layer::ALL
        .into_iter()
        .map(|layer| {
            let data = library::load(layer).unwrap();
            assert_eq!(data.sample_rate as usize, RATE, "{layer:?}");
            (0..data.num_frames())
                .filter_map(|index| data.frame_at_index(index))
                .collect()
        })
        .collect()
}

#[test]
fn every_recording_loops_without_a_click() {
    for (layer, frames) in Layer::ALL.into_iter().zip(recordings()) {
        assert!(frames.len() > 20 * RATE, "{layer:?}: {}", frames.len());
        let step = |from: Frame, to: Frame| {
            (to.left - from.left)
                .abs()
                .max((to.right - from.right).abs())
        };
        let mut steps: Vec<f32> = frames
            .windows(2)
            .map(|pair| step(pair[0], pair[1]))
            .collect();
        steps.sort_unstable_by(f32::total_cmp);
        let usual = steps[steps.len() * 999 / 1_000];
        let seam = step(frames[frames.len() - 1], frames[0]);
        assert!(seam <= usual.max(0.002), "{layer:?}: {seam} over {usual}");
    }
}

#[test]
#[ignore = "needs the real data folder"]
fn renders_the_sound_of_real_places() {
    let data = PathBuf::from(std::env::var("EARTH_DATA").unwrap());
    let target = std::env::var_os("SOUND_SAMPLES").map(PathBuf::from);
    let mut sensor = Sensor::open(&data, &data.join("regions"));
    let recordings = recordings();
    for place in places() {
        let scene = Scene {
            precipitation_mm_h: place.rain_mm_h.or(Some(0.0)),
            ..sensor.scene(place.listener)
        };
        let found = mix(&scene);
        let audible: Vec<(Layer, f32)> = Layer::ALL
            .into_iter()
            .map(|layer| (layer, (found.gain(layer) * 100.0).round() / 100.0))
            .filter(|(_, gain)| *gain > 0.0)
            .collect();
        println!("{}: {scene:?}\n    {audible:?}", place.name);
        assert_eq!(found.is_silent(), place.name == "space", "{}", place.name);
        let frames = render(&recordings, &found, SoundSettings::default().volume);
        assert!(frames.iter().all(|frame| frame.left.abs() < 1.0));
        if let Some(folder) = &target {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(format!("{}.wav", place.name)), wave(&frames)).unwrap();
        }
    }
}
