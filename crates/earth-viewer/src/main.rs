mod airports;
mod body_style;
mod buildings;
mod camera;
mod city_details;
mod clock;
mod format;
mod ground_rings;
mod ground_surface;
mod helicopter;
mod known_places;
mod layers;
mod loader;
mod menu;
mod names;
mod offscreen;
mod options;
mod pass_times;
mod places;
mod quality;
mod railways;
mod remarkable;
mod renderer;
mod search;
mod settings;
mod settings_panel;
mod sound;
mod startup;
mod stats;
mod streets;
mod tile_stream;
mod uploader;
mod vegetation;
mod viewer;
mod visibility;
mod walker;
mod window;
mod world_roads;
mod zoom_path;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use camera::{Camera, CameraMode};
use clock::Clock;
use earth_core::geodesy::Geodetic;
use helicopter::Helicopter;
use loader::TerrainFolders;
use options::{Focus, Options, USAGE};
use settings::file::{Store, user_file};
use settings::{Facades, Settings};
use viewer::Viewer;

fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("Erro: {message}");
            ExitCode::FAILURE
        }
    }
}

fn start() -> Result<(), String> {
    let options =
        Options::parse(std::env::args().skip(1)).map_err(|error| format!("{error}\n\n{USAGE}"))?;
    if options.help {
        println!("{USAGE}");
        return Ok(());
    }
    let is_window = options.screenshot.is_none() && !options.benchmark;
    let screenshot = options.screenshot.clone();
    let benchmarks = options.benchmark;
    let size = options.size;
    let build = move || prepare_viewer(options, is_window);
    match screenshot {
        _ if benchmarks => offscreen::benchmark(build()?),
        Some(path) => offscreen::capture(build()?, &path, size),
        None => window::run(build),
    }
}

fn prepare_viewer(options: Options, is_window: bool) -> Result<Viewer, String> {
    let mut camera = Camera::new(
        options.latitude,
        options.longitude,
        options.altitude,
        options.tilt,
        options.heading,
    );
    let standing = options.place.filter(|_| options.mode != CameraMode::Orbit);
    if let Some(place) = standing {
        camera.stand_at(place);
    } else if options.mode != CameraMode::Orbit {
        let eye = Geodetic::new(options.latitude, options.longitude, options.altitude);
        camera.place_walker(eye, options.heading, options.tilt - 90.0);
    }
    if options.mode == CameraMode::Helicopter {
        let mut helicopter = Helicopter::new(options.height_above_ground, options.speed);
        helicopter.is_moving = options.screenshot.is_none();
        camera.take_off(helicopter);
        if options.tilt == 0.0 && standing.is_none() {
            camera.look_ahead();
        }
    }
    if options.mode == CameraMode::Ground {
        camera.land();
        if options.tilt > 90.0 {
            camera.raise_eyes(options.tilt - 90.0);
        }
    }
    let clock = options.time.map_or_else(Clock::live, Clock::fixed);
    let mut viewer = Viewer::new(terrain_folders(), camera, clock, options.exaggeration)?;
    match options.focus {
        Some(Focus::Body(body)) => viewer.travel_to(body),
        Some(Focus::System) => viewer.show_system(),
        None => {}
    }
    if let Some(place) = options.place.filter(|_| standing.is_none()) {
        viewer.visit(place);
    }
    let mut store = Store::open(is_window.then(user_file).flatten());
    store.for_this_run(|settings| override_settings(settings, &options));
    viewer.load_settings(store);
    viewer.is_clean = options.is_clean;
    if let Some(text) = &options.search {
        viewer.open_search(text);
    }
    viewer
        .quality
        .pin_scale(options.render_scale.map(|percent| percent / 100.0));
    if options.shows_settings {
        viewer.open_settings();
    }
    viewer.camera.finish_flight();
    Ok(viewer)
}

fn override_settings(settings: &mut Settings, options: &Options) {
    if let Some(profile) = options.quality {
        settings.apply(profile);
    }
    if let Some(percent) = options.render_scale {
        settings.graphics.render_scale = percent.round() as u32;
        settings.graphics.upscales = true;
    }
    if !options.shows_facades {
        settings.graphics.facades = Facades::Off;
    }
    if let Some(size) = options.text_size {
        settings.text_size = size;
    }
}

fn terrain_folders() -> TerrainFolders {
    let local = PathBuf::from("data");
    let data = if local.join("terrain").is_dir() {
        local
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
    };
    TerrainFolders {
        global: data.join("terrain"),
        regions: data.join("regions"),
    }
}
