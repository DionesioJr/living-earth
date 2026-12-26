use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use earth_core::soundscape::{Layer, Mix, mix};
use kira::sound::static_sound::StaticSoundHandle;
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Tween};

use super::library;
use super::sensing::Sensor;
use super::{Shared, SoundSettings};

const STEP: Duration = Duration::from_millis(400);
const FADE: Duration = Duration::from_millis(1_500);
const FRAMES_STOPPED_AFTER: Duration = Duration::from_secs(3);
const UNFOCUSED_FOR_LONG: Duration = Duration::from_secs(30);

struct Player {
    _manager: AudioManager,
    loops: Vec<(Layer, StaticSoundHandle)>,
}

impl Player {
    fn open() -> Result<Self, String> {
        let mut manager = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
            .map_err(|error| format!("nenhum dispositivo de áudio ({error})"))?;
        let loops = Layer::ALL
            .into_iter()
            .map(|layer| {
                let data = library::load(layer)
                    .map_err(|error| format!("gravação ilegível ({error})"))?
                    .loop_region(..)
                    .volume(Decibels::SILENCE);
                let handle = manager
                    .play(data)
                    .map_err(|error| format!("não foi possível tocar ({error})"))?;
                Ok((layer, handle))
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            _manager: manager,
            loops,
        })
    }

    fn set(&mut self, mix: &Mix, volume: f32) {
        let tween = Tween {
            duration: FADE,
            ..Tween::default()
        };
        for (layer, handle) in &mut self.loops {
            handle.set_volume(decibels(mix.gain(*layer) * volume), tween);
        }
    }
}

pub(super) fn decibels(gain: f32) -> Decibels {
    if gain > 0.0 {
        Decibels((20.0 * gain.log10()).max(Decibels::SILENCE.0))
    } else {
        Decibels::SILENCE
    }
}

fn is_audible(
    settings: SoundSettings,
    since_frame: Duration,
    unfocused_for: Option<Duration>,
) -> bool {
    settings.enabled
        && since_frame < FRAMES_STOPPED_AFTER
        && unfocused_for.is_none_or(|time| time < UNFOCUSED_FOR_LONG)
}

pub(super) fn run(shared: &Arc<Mutex<Shared>>, data: &Path, regions: &Path) {
    let mut player = match Player::open() {
        Ok(player) => player,
        Err(problem) => {
            eprintln!("Som ambiente desligado: {problem}");
            return;
        }
    };
    let mut sensor = Sensor::open(data, regions);
    while Arc::strong_count(shared) > 1 {
        thread::sleep(STEP);
        let (settings, heard, unfocused_since) = {
            let shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            (shared.settings, shared.heard, shared.unfocused_since)
        };
        let unfocused_for = unfocused_since.map(|since: Instant| since.elapsed());
        let heard = heard.filter(|(_, at)| is_audible(settings, at.elapsed(), unfocused_for));
        match heard {
            Some((listener, _)) => {
                player.set(&mix(&sensor.scene(listener)), settings.volume);
            }
            None => player.set(&Mix::default(), 0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_when_hidden_or_unfocused_for_long() {
        let settings = SoundSettings::default();
        let soon = Duration::from_millis(100);
        let long = Duration::from_secs(60);
        assert!(is_audible(settings, soon, None));
        assert!(is_audible(settings, soon, Some(soon)));
        assert!(!is_audible(settings, soon, Some(long)));
        assert!(!is_audible(settings, long, None));
        let off = SoundSettings {
            enabled: false,
            ..settings
        };
        assert!(!is_audible(off, soon, None));
    }

    #[test]
    fn silence_and_full_volume_in_decibels() {
        assert_eq!(decibels(0.0), Decibels::SILENCE);
        assert_eq!(decibels(1.0), Decibels::IDENTITY);
        assert!((decibels(0.5).0 + 6.02).abs() < 0.01);
    }
}
