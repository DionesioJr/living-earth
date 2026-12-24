use earth_core::solar::{FIRST_VALID_YEAR, LAST_VALID_YEAR};
use earth_core::time::{CivilTime, Instant};

const RATES: [f64; 6] = [1.0, 60.0, 600.0, 3_600.0, 21_600.0, 86_400.0];

pub struct Clock {
    simulated: Option<Instant>,
    rate_index: usize,
    paused: bool,
}

impl Clock {
    pub fn live() -> Self {
        Self {
            simulated: None,
            rate_index: 0,
            paused: false,
        }
    }

    pub fn fixed(instant: Instant) -> Self {
        Self {
            simulated: Some(clamp_to_valid_years(instant)),
            rate_index: 0,
            paused: true,
        }
    }

    pub fn now(&self) -> Instant {
        self.simulated
            .unwrap_or_else(|| clamp_to_valid_years(Instant::now()))
    }

    pub fn advance(&mut self, seconds: f64) {
        if let Some(instant) = self.simulated
            && !self.paused
        {
            let moved = instant.plus_seconds(seconds * self.rate());
            self.simulated = Some(clamp_to_valid_years(moved));
        }
    }

    pub fn step(&mut self, seconds: f64) {
        self.simulated = Some(clamp_to_valid_years(self.now().plus_seconds(seconds)));
    }

    pub fn toggle_pause(&mut self) {
        self.simulated = Some(self.now());
        self.paused = !self.paused;
    }

    pub fn faster(&mut self) {
        self.set_rate(self.rate_index + 1);
    }

    pub fn slower(&mut self) {
        self.set_rate(self.rate_index.saturating_sub(1));
    }

    pub fn return_to_now(&mut self) {
        *self = Self::live();
    }

    pub fn is_live(&self) -> bool {
        self.simulated.is_none()
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn rate(&self) -> f64 {
        RATES[self.rate_index]
    }

    fn set_rate(&mut self, index: usize) {
        self.simulated = Some(self.now());
        self.rate_index = index.min(RATES.len() - 1);
        self.paused = false;
    }
}

fn clamp_to_valid_years(instant: Instant) -> Instant {
    let start_of = |year| {
        Instant::from_civil(CivilTime {
            year,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
        })
        .unix_seconds
    };
    Instant {
        unix_seconds: instant.unix_seconds.clamp(
            start_of(FIRST_VALID_YEAR),
            start_of(LAST_VALID_YEAR + 1) - 1.0,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start() -> Instant {
        Instant {
            unix_seconds: 1.8e9,
        }
    }

    #[test]
    fn runs_live_by_default() {
        let clock = Clock::live();
        assert!(clock.is_live());
        assert!((clock.now().unix_seconds - Instant::now().unix_seconds).abs() < 1.0);
    }

    #[test]
    fn pauses_speeds_up_steps_and_returns() {
        let mut clock = Clock::fixed(start());
        clock.advance(5.0);
        assert_eq!(clock.now(), start());
        clock.toggle_pause();
        clock.advance(5.0);
        assert_eq!(clock.now(), start().plus_seconds(5.0));
        clock.faster();
        clock.advance(1.0);
        assert_eq!(clock.now(), start().plus_seconds(65.0));
        clock.step(-86_400.0);
        assert_eq!(clock.now(), start().plus_seconds(65.0 - 86_400.0));
        assert!(!clock.is_live());
        clock.return_to_now();
        assert!(clock.is_live() && !clock.is_paused());
    }

    #[test]
    fn never_leaves_the_years_the_ephemerides_cover() {
        let mut clock = Clock::fixed(start());
        clock.step(1.0e12);
        assert_eq!(clock.now().civil().year, LAST_VALID_YEAR);
        clock.step(-1.0e12);
        assert_eq!(clock.now().civil().year, FIRST_VALID_YEAR);
    }
}
