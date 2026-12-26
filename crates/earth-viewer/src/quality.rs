use glam::DVec3;

use crate::settings::{Distance, Settings};

const IMPROVEMENT: f64 = 1.06;
const REDUCTION: f64 = 0.88;
const FAST_REDUCTION: f64 = 0.70;
const FARTHEST_REACH: f64 = 2.0;
const NEAREST_REACH: f64 = 0.4;
const BALANCED_REACH: f64 = 1.0;
const SLOW_WINDOWS_TO_REDUCE: u32 = 2;
const FAST_WINDOWS_TO_RETRY: u32 = 40;
const SAME_PLACE_M: f64 = 1_000.0;
const SCALES: [f64; 4] = [1.0, 0.77, 0.67, 0.59];
const FAST_WINDOWS_TO_SHARPEN: u32 = 8;
const REDUCE_BELOW_LIMIT: f64 = 0.95;
const IMPROVE_BELOW_LIMIT: f64 = 0.975;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    pub reach: f64,
    pub scale: f64,
    pub upscales: bool,
    pub minimum_rate: Option<u32>,
    pub rate_limit: Option<u32>,
}

#[derive(Debug)]
pub struct Quality {
    wanted: Wanted,
    reach: f64,
    ceiling: f64,
    ceiling_place: DVec3,
    slow_windows: u32,
    fast_windows: u32,
    reductions: u32,
    scale_step: usize,
    pinned_scale: Option<f64>,
}

impl From<&Settings> for Wanted {
    fn from(settings: &Settings) -> Self {
        let graphics = &settings.graphics;
        Self {
            reach: graphics.view.reach(),
            scale: f64::from(graphics.render_scale) / 100.0,
            upscales: graphics.upscales,
            minimum_rate: graphics.automatic.then_some(settings.target_rate),
            rate_limit: (settings.rate_limit > 0).then_some(settings.rate_limit),
        }
    }
}

impl Wanted {
    fn thresholds(&self) -> (f64, f64) {
        let (reduce, improve): (f64, f64) = match self.minimum_rate {
            Some(30) => (34.0, 44.0),
            Some(45) => (47.0, 56.0),
            Some(60) => (57.0, 59.0),
            _ => (28.0, 36.0),
        };
        match self.rate_limit.map(f64::from) {
            Some(limit) => (
                reduce.min(limit * REDUCE_BELOW_LIMIT),
                improve.min(limit * IMPROVE_BELOW_LIMIT),
            ),
            None => (reduce, improve),
        }
    }
}

fn step_nearest(scale: f64) -> usize {
    (0..SCALES.len())
        .min_by(|a, b| {
            (SCALES[*a] - scale)
                .abs()
                .total_cmp(&(SCALES[*b] - scale).abs())
        })
        .unwrap_or(0)
}

impl Quality {
    pub fn new(wanted: Wanted) -> Self {
        let is_automatic = wanted.minimum_rate.is_some();
        Self {
            wanted,
            reach: if is_automatic {
                BALANCED_REACH
            } else {
                wanted.reach
            },
            ceiling: FARTHEST_REACH,
            ceiling_place: DVec3::ZERO,
            slow_windows: 0,
            fast_windows: 0,
            reductions: 0,
            scale_step: 0,
            pinned_scale: None,
        }
    }

    pub fn follow(&mut self, wanted: Wanted) {
        if wanted == self.wanted {
            return;
        }
        let was_automatic = self.wanted.minimum_rate.is_some();
        self.wanted = wanted;
        self.ceiling = FARTHEST_REACH;
        self.slow_windows = 0;
        self.fast_windows = 0;
        if wanted.minimum_rate.is_some() {
            if !was_automatic {
                self.scale_step = step_nearest(self.scale_step_source());
            }
            return;
        }
        if wanted.reach < self.reach {
            self.release();
        }
        self.reach = wanted.reach;
    }

    fn scale_step_source(&self) -> f64 {
        if self.wanted.upscales {
            self.wanted.scale
        } else {
            1.0
        }
    }

    pub fn release(&mut self) {
        self.reductions += 1;
    }

    pub fn reach(&self) -> f64 {
        self.reach
    }

    pub fn reductions(&self) -> u32 {
        self.reductions
    }

    pub fn pin_scale(&mut self, scale: Option<f64>) {
        self.pinned_scale = scale;
    }

    pub fn render_scale(&self) -> f64 {
        let chosen = if !self.wanted.upscales {
            1.0
        } else if self.wanted.minimum_rate.is_some() {
            SCALES[self.scale_step]
        } else {
            self.wanted.scale
        };
        self.pinned_scale.unwrap_or(chosen)
    }

    pub fn observe(&mut self, frames_per_second: f64, is_loading: bool, eye: DVec3) {
        let Some(minimum) = self.wanted.minimum_rate else {
            return;
        };
        let (reduce_below, improve_above) = self.wanted.thresholds();
        if frames_per_second < reduce_below {
            self.slow_windows += 1;
            self.fast_windows = 0;
            if self.slow_windows >= SLOW_WINDOWS_TO_REDUCE {
                self.slow_windows = 0;
                if self.reach <= BALANCED_REACH && self.can_shrink() {
                    self.scale_step += 1;
                    return;
                }
                let reduction = if frames_per_second < f64::from(minimum).min(reduce_below) {
                    FAST_REDUCTION
                } else {
                    REDUCTION
                };
                let nearest = if self.reach > BALANCED_REACH && self.can_shrink() {
                    BALANCED_REACH
                } else {
                    NEAREST_REACH
                };
                self.reach = (self.reach * reduction).max(nearest);
                (self.ceiling, self.ceiling_place) = (self.reach, eye);
                self.release();
            }
            return;
        }
        self.slow_windows = 0;
        if frames_per_second <= improve_above {
            self.fast_windows = 0;
        } else if !is_loading {
            self.fast_windows += 1;
            let is_shrunk =
                self.wanted.upscales && self.pinned_scale.is_none() && self.scale_step > 0;
            if is_shrunk && self.reach >= BALANCED_REACH {
                let growth = (SCALES[self.scale_step - 1] / SCALES[self.scale_step]).powi(2);
                let needed = reduce_below * growth;
                let (threshold, windows) = if needed > improve_above && minimum >= 45 {
                    (improve_above, FAST_WINDOWS_TO_RETRY)
                } else {
                    (needed, FAST_WINDOWS_TO_SHARPEN)
                };
                if self.fast_windows >= windows && frames_per_second > threshold {
                    self.scale_step -= 1;
                    self.fast_windows = 0;
                }
                return;
            }
            if self.fast_windows >= FAST_WINDOWS_TO_RETRY {
                self.ceiling = if eye.distance(self.ceiling_place) > SAME_PLACE_M {
                    FARTHEST_REACH
                } else {
                    (self.ceiling * IMPROVEMENT).min(FARTHEST_REACH)
                };
                self.fast_windows = 0;
            }
            let farthest = if is_shrunk {
                BALANCED_REACH
            } else {
                Distance::Farthest.reach()
            };
            self.reach = (self.reach * IMPROVEMENT).min(self.ceiling).min(farthest);
        }
    }

    fn can_shrink(&self) -> bool {
        self.wanted.upscales && self.pinned_scale.is_none() && self.scale_step + 1 < SCALES.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Profile;

    const LOWEST_RATE: f64 = 24.0;

    const HERE: DVec3 = DVec3::new(6.4e6, 0.0, 0.0);

    fn automatic(minimum: u32) -> Quality {
        let mut settings = Settings::default();
        settings.apply(Profile::Automatic);
        settings.target_rate = minimum;
        Quality::new(Wanted::from(&settings))
    }

    fn chosen(profile: Profile) -> Wanted {
        let mut settings = Settings::default();
        settings.apply(profile);
        Wanted::from(&settings)
    }

    fn settle(quality: &mut Quality, rate: impl Fn(f64) -> f64) -> f64 {
        for _ in 0..200 {
            quality.observe(rate(quality.reach()), false, HERE);
        }
        rate(quality.reach())
    }

    #[test]
    fn automatic_uses_the_spare_time_without_going_below_the_minimum() {
        let mut quality = automatic(24);
        let slow_card = |reach: f64| 1000.0 / (12.0 + 18.0 * reach * reach);
        assert!(settle(&mut quality, slow_card) >= LOWEST_RATE);
        assert!(quality.reach() > 0.8 && quality.reach() < 1.3);
        let heavier_place = |reach: f64| 1000.0 / (20.0 + 60.0 * reach * reach);
        assert!(settle(&mut quality, heavier_place) >= LOWEST_RATE);
    }

    #[test]
    fn turning_in_place_settles_and_moving_away_tries_again() {
        let mut quality = automatic(24);
        let toward_sea = |_: f64| 60.0;
        let toward_city = |reach: f64| 1000.0 / (12.0 + 18.0 * reach * reach);
        settle(&mut quality, toward_sea);
        settle(&mut quality, toward_city);
        let settled = quality.reach();
        for window in 0..200 {
            let rate = if window / 4 % 2 == 0 {
                toward_sea(quality.reach())
            } else {
                toward_city(quality.reach())
            };
            quality.observe(rate, false, HERE);
            assert_eq!(quality.reach(), settled);
        }
        for _ in 0..200 {
            quality.observe(60.0, false, HERE + DVec3::Y * 5_000.0);
        }
        assert_eq!(quality.reach(), FARTHEST_REACH);
    }

    #[test]
    fn reach_holds_still_while_moving_between_light_and_heavy_views() {
        let mut quality = automatic(24);
        let toward_sea = |_: f64| 60.0;
        let toward_city = |reach: f64| 1000.0 / (12.0 + 18.0 * reach * reach);
        let mut travelled = 0.0;
        let mut observe = |quality: &mut Quality, window: usize| {
            travelled += 500.0;
            let rate = if (window / 8).is_multiple_of(2) {
                toward_sea(quality.reach())
            } else {
                toward_city(quality.reach())
            };
            quality.observe(rate, false, HERE + DVec3::Y * travelled);
        };
        for window in 0..80 {
            observe(&mut quality, window);
        }
        let settled = quality.reach();
        for window in 80..400 {
            observe(&mut quality, window);
            assert_eq!(quality.reach(), settled, "window {window}");
        }
    }

    #[test]
    fn recovers_in_place_after_the_computer_was_busy() {
        let mut quality = automatic(24);
        settle(&mut quality, |_| 5.0);
        assert_eq!(quality.reach(), NEAREST_REACH);
        for _ in 0..FAST_WINDOWS_TO_RETRY * 30 {
            quality.observe(60.0, false, HERE);
        }
        assert_eq!(quality.reach(), FARTHEST_REACH);
    }

    #[test]
    fn every_reduction_is_counted_even_at_the_nearest_reach() {
        let mut quality = automatic(24);
        settle(&mut quality, |_| 5.0);
        assert_eq!(quality.reductions(), 97);
        quality.follow(chosen(Profile::Quality));
        assert_eq!(quality.reductions(), 97);
        quality.follow(chosen(Profile::Performance));
        assert_eq!(quality.reductions(), 98);
    }

    #[test]
    fn a_single_slow_moment_changes_nothing() {
        let mut quality = automatic(24);
        quality.observe(10.0, false, HERE);
        quality.observe(30.0, false, HERE);
        quality.observe(10.0, false, HERE);
        assert_eq!(quality.reach(), BALANCED_REACH);
    }

    #[test]
    fn only_the_automatic_profile_changes_by_itself() {
        for (profile, _, _) in <Profile as crate::settings::Choice>::ALL {
            let mut quality = Quality::new(chosen(*profile));
            let before = (quality.reach(), quality.render_scale());
            settle(&mut quality, |_| 5.0);
            let after = (quality.reach(), quality.render_scale());
            assert_eq!(
                before != after,
                *profile == Profile::Automatic,
                "{profile:?}"
            );
        }
    }

    #[test]
    fn the_default_never_loses_detail_in_a_slow_computer() {
        let mut quality = Quality::new(Wanted::from(&Settings::default()));
        settle(&mut quality, |_| 2.0);
        assert_eq!((quality.reach(), quality.render_scale()), (1.5, 1.0));
        assert_eq!(quality.reductions(), 0);
    }

    #[test]
    fn a_higher_minimum_gives_up_more_detail() {
        for (minimum, rate) in [(30, 32.0), (45, 40.0), (60, 50.0)] {
            let mut quality = automatic(minimum);
            settle(&mut quality, |_| rate);
            assert_eq!(quality.reach(), NEAREST_REACH, "{minimum}");
        }
        let mut quality = automatic(24);
        settle(&mut quality, |_| 32.0);
        assert_eq!(quality.reach(), BALANCED_REACH);
    }

    #[test]
    fn a_rate_limit_below_the_minimum_does_not_count_as_slow() {
        let mut settings = Settings::default();
        settings.apply(Profile::Automatic);
        (settings.target_rate, settings.rate_limit) = (60, 30);
        let mut quality = Quality::new(Wanted::from(&settings));
        settle(&mut quality, |_| 30.0);
        assert!(quality.reach() >= BALANCED_REACH);
        assert_eq!(quality.render_scale(), 1.0);
    }

    #[test]
    fn does_not_improve_while_loading() {
        let mut quality = automatic(24);
        quality.observe(60.0, true, HERE);
        assert_eq!(quality.reach(), BALANCED_REACH);
    }

    #[test]
    fn resolution_shrinks_before_reach_and_returns_only_with_room() {
        let mut quality = automatic(24);
        for scale in [0.77, 0.67, 0.59] {
            quality.observe(20.0, false, HERE);
            quality.observe(20.0, false, HERE);
            assert_eq!(quality.render_scale(), scale);
            assert_eq!(quality.reach(), BALANCED_REACH);
        }
        settle(&mut quality, |_| 30.0);
        assert_eq!(quality.render_scale(), 0.59);
        settle(&mut quality, |_| 40.0);
        assert_eq!(quality.render_scale(), 0.77);
        settle(&mut quality, |_| 60.0);
        assert_eq!(quality.render_scale(), 1.0);
        assert!(quality.reach() > BALANCED_REACH);
    }

    #[test]
    fn switched_off_upscaling_cuts_the_reach_at_once() {
        let mut quality = automatic(24);
        let mut settings = Settings::default();
        settings.apply(Profile::Automatic);
        settings.graphics.upscales = false;
        quality.follow(Wanted::from(&settings));
        quality.observe(20.0, false, HERE);
        quality.observe(20.0, false, HERE);
        assert_eq!(quality.render_scale(), 1.0);
        assert!(quality.reach() < BALANCED_REACH);
    }
}
