mod library;
#[cfg(test)]
mod render;
mod sensing;
mod worker;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::thread;
use std::time::Instant;

use crate::settings::DEFAULT_SOUND_VOLUME;

pub const CREDIT: &str = "Sons: gravações CC0 de Freesound (kyles, CHallSmith, TRP, felix.blume, jmbphilmes, marc.om, HECKFRICKER), iNaturalist e Wikimedia Commons (Icoeng), editadas";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundSettings {
    pub enabled: bool,
    pub volume: f32,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self::at(DEFAULT_SOUND_VOLUME)
    }
}

impl SoundSettings {
    pub fn at(percent: u32) -> Self {
        Self {
            enabled: percent > 0,
            volume: percent as f32 / 100.0,
        }
    }

    pub fn percent(self) -> u32 {
        (self.volume * 100.0).round() as u32
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Listener {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub altitude_m: f64,
    pub height_above_ground_m: f64,
    pub is_underwater: bool,
    pub sun_elevation_deg: f64,
}

#[derive(Default)]
struct Shared {
    settings: SoundSettings,
    heard: Option<(Listener, Instant)>,
    unfocused_since: Option<Instant>,
}

pub struct Sound {
    pub settings: SoundSettings,
    data: PathBuf,
    regions: PathBuf,
    shared: Option<Arc<Mutex<Shared>>>,
}

impl Sound {
    pub fn new(data: &Path, regions: &Path) -> Self {
        Self {
            settings: SoundSettings::default(),
            data: data.to_path_buf(),
            regions: regions.to_path_buf(),
            shared: None,
        }
    }

    pub fn start(&mut self) {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (heard, data, regions) = (shared.clone(), self.data.clone(), self.regions.clone());
        let spawned = thread::Builder::new()
            .name("sound".to_owned())
            .spawn(move || worker::run(&heard, &data, &regions));
        match spawned {
            Ok(_) => self.shared = Some(shared),
            Err(error) => eprintln!("Som ambiente desligado: {error}"),
        }
    }

    pub fn hear(&self, listener: Listener) {
        let Some(shared) = &self.shared else {
            return;
        };
        let mut shared = match shared.try_lock() {
            Ok(shared) => shared,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        shared.settings = self.settings;
        shared.heard = Some((listener, Instant::now()));
    }

    pub fn focus(&self, is_focused: bool) {
        if let Some(shared) = &self.shared {
            let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            shared.unfocused_since = (!is_focused).then(Instant::now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_volume_is_silence() {
        assert_eq!(SoundSettings::default().percent(), DEFAULT_SOUND_VOLUME);
        assert!(SoundSettings::at(15).enabled);
        assert!(!SoundSettings::at(0).enabled);
    }
}
