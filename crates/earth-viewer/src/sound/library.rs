use std::io::Cursor;

use earth_core::soundscape::Layer;
use kira::sound::FromFileError;
use kira::sound::static_sound::StaticSoundData;

macro_rules! sound {
    ($name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sounds/",
            $name,
            ".ogg"
        ))
    };
}

fn file(layer: Layer) -> &'static [u8] {
    match layer {
        Layer::SurfNear => sound!("surf_near"),
        Layer::SurfFar => sound!("surf_far"),
        Layer::Water => sound!("water"),
        Layer::Trees => sound!("wind_trees"),
        Layer::Wind => sound!("wind_open"),
        Layer::RainLight => sound!("rain_light"),
        Layer::RainHeavy => sound!("rain_heavy"),
        Layer::Birds => sound!("birds_morning"),
        Layer::Kiskadee => sound!("kiskadee"),
        Layer::Thrush => sound!("thrush"),
        Layer::Night => sound!("night"),
        Layer::City => sound!("city"),
    }
}

pub fn load(layer: Layer) -> Result<StaticSoundData, FromFileError> {
    StaticSoundData::from_cursor(Cursor::new(file(layer)))
}
