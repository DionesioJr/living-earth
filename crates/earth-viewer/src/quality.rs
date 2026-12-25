use glam::DVec3;

pub const LOWEST_RATE: f64 = 24.0;
const RATE_TO_REDUCE: f64 = 28.0;
const RATE_TO_IMPROVE: f64 = 36.0;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QualityMode {
    Automatic,
    Low,
    Medium,
    High,
    Maximum,
}

#[derive(Debug)]
pub struct Quality {
    mode: QualityMode,
    reach: f64,
    ceiling: f64,
    ceiling_place: DVec3,
    slow_windows: u32,
    fast_windows: u32,
    reductions: u32,
    upscales: bool,
    scale_step: usize,
    pinned_scale: Option<f64>,
}

impl QualityMode {
    pub const ALL: [Self; 5] = [
        Self::Automatic,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::Maximum,
    ];

    pub fn from_option(text: &str) -> Option<Self> {
        match text {
            "auto" => Some(Self::Automatic),
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "max" => Some(Self::Maximum),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Automatic => "automática",
            Self::Low => "baixa",
            Self::Medium => "média",
            Self::High => "alta",
            Self::Maximum => "máxima",
        }
    }

    pub fn next(self) -> Self {
        let position = Self::ALL.iter().position(|mode| *mode == self);
        Self::ALL[position.map_or(0, |index| (index + 1) % Self::ALL.len())]
    }

    fn fixed_reach(self) -> Option<f64> {
        match self {
            Self::Automatic => None,
            Self::Low => Some(0.5),
            Self::Medium => Some(BALANCED_REACH),
            Self::High => Some(1.5),
            Self::Maximum => Some(FARTHEST_REACH),
        }
    }

    fn fixed_scale_step(self) -> Option<usize> {
        match self {
            Self::Automatic => None,
            Self::Low => Some(2),
            Self::Medium => Some(1),
            Self::High | Self::Maximum => Some(0),
        }
    }
}

impl Quality {
    pub fn new(mode: QualityMode) -> Self {
        Self {
            mode,
            reach: mode.fixed_reach().unwrap_or(BALANCED_REACH),
            ceiling: FARTHEST_REACH,
            ceiling_place: DVec3::ZERO,
            slow_windows: 0,
            fast_windows: 0,
            reductions: 0,
            upscales: true,
            scale_step: mode.fixed_scale_step().unwrap_or(0),
            pinned_scale: None,
        }
    }

    pub fn mode(&self) -> QualityMode {
        self.mode
    }

    pub fn reach(&self) -> f64 {
        self.reach
    }

    pub fn reductions(&self) -> u32 {
        self.reductions
    }

    pub fn upscales(&self) -> bool {
        self.upscales
    }

    pub fn toggle_upscaling(&mut self) {
        self.upscales = !self.upscales;
        self.pinned_scale = None;
    }

    pub fn pin_scale(&mut self, scale: f64) {
        self.pinned_scale = Some(scale);
    }

    pub fn render_scale(&self) -> f64 {
        let automatic = if self.upscales {
            SCALES[self.scale_step]
        } else {
            1.0
        };
        self.pinned_scale.unwrap_or(automatic)
    }

    pub fn change_mode(&mut self, mode: QualityMode) {
        self.mode = mode;
        self.scale_step = mode.fixed_scale_step().unwrap_or(self.scale_step);
        let reach = mode.fixed_reach().unwrap_or(self.reach);
        if reach < self.reach {
            self.reductions += 1;
        }
        self.reach = reach;
        self.ceiling = FARTHEST_REACH;
        self.slow_windows = 0;
    }

    pub fn observe(&mut self, frames_per_second: f64, is_loading: bool, eye: DVec3) {
        if self.mode != QualityMode::Automatic {
            return;
        }
        if frames_per_second < RATE_TO_REDUCE {
            self.slow_windows += 1;
            self.fast_windows = 0;
            if self.slow_windows >= SLOW_WINDOWS_TO_REDUCE {
                self.slow_windows = 0;
                if self.reach <= BALANCED_REACH && self.can_shrink() {
                    self.scale_step += 1;
                    return;
                }
                let reduction = if frames_per_second < LOWEST_RATE {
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
                self.reductions += 1;
            }
            return;
        }
        self.slow_windows = 0;
        if frames_per_second <= RATE_TO_IMPROVE {
            self.fast_windows = 0;
        } else if !is_loading {
            self.fast_windows += 1;
            let is_shrunk = self.upscales && self.pinned_scale.is_none() && self.scale_step > 0;
            if is_shrunk && self.reach >= BALANCED_REACH {
                let growth = (SCALES[self.scale_step - 1] / SCALES[self.scale_step]).powi(2);
                if self.fast_windows >= FAST_WINDOWS_TO_SHARPEN
                    && frames_per_second > RATE_TO_REDUCE * growth
                {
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
                FARTHEST_REACH
            };
            self.reach = (self.reach * IMPROVEMENT).min(self.ceiling).min(farthest);
        }
    }

    fn can_shrink(&self) -> bool {
        self.upscales && self.pinned_scale.is_none() && self.scale_step + 1 < SCALES.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: DVec3 = DVec3::new(6.4e6, 0.0, 0.0);

    fn settle(quality: &mut Quality, rate: impl Fn(f64) -> f64) -> f64 {
        for _ in 0..200 {
            quality.observe(rate(quality.reach()), false, HERE);
        }
        rate(quality.reach())
    }

    #[test]
    fn automatic_uses_the_spare_time_without_going_below_the_minimum() {
        let mut quality = Quality::new(QualityMode::Automatic);
        let slow_card = |reach: f64| 1000.0 / (12.0 + 18.0 * reach * reach);
        assert!(settle(&mut quality, slow_card) >= LOWEST_RATE);
        assert!(quality.reach() > 0.8 && quality.reach() < 1.3);
        let heavier_place = |reach: f64| 1000.0 / (20.0 + 60.0 * reach * reach);
        assert!(settle(&mut quality, heavier_place) >= LOWEST_RATE);
    }

    #[test]
    fn turning_in_place_settles_and_moving_away_tries_again() {
        let mut quality = Quality::new(QualityMode::Automatic);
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
        let mut quality = Quality::new(QualityMode::Automatic);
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
        let mut quality = Quality::new(QualityMode::Automatic);
        settle(&mut quality, |_| 5.0);
        assert_eq!(quality.reach(), NEAREST_REACH);
        for _ in 0..FAST_WINDOWS_TO_RETRY * 30 {
            quality.observe(60.0, false, HERE);
        }
        assert_eq!(quality.reach(), FARTHEST_REACH);
    }

    #[test]
    fn every_reduction_is_counted_even_at_the_nearest_reach() {
        let mut quality = Quality::new(QualityMode::Automatic);
        settle(&mut quality, |_| 5.0);
        assert_eq!(quality.reductions(), 97);
        quality.change_mode(QualityMode::High);
        assert_eq!(quality.reductions(), 97);
        quality.change_mode(QualityMode::Low);
        assert_eq!(quality.reductions(), 98);
    }

    #[test]
    fn a_single_slow_moment_changes_nothing() {
        let mut quality = Quality::new(QualityMode::Automatic);
        quality.observe(10.0, false, HERE);
        quality.observe(30.0, false, HERE);
        quality.observe(10.0, false, HERE);
        assert_eq!(quality.reach(), BALANCED_REACH);
    }

    #[test]
    fn chosen_quality_never_changes_by_itself() {
        let mut quality = Quality::new(QualityMode::High);
        settle(&mut quality, |_| 5.0);
        assert_eq!(quality.reach(), 1.5);
        quality.change_mode(QualityMode::Automatic);
        settle(&mut quality, |_| 5.0);
        assert_eq!(quality.reach(), NEAREST_REACH);
    }

    #[test]
    fn does_not_improve_while_loading() {
        let mut quality = Quality::new(QualityMode::Automatic);
        quality.observe(60.0, true, HERE);
        assert_eq!(quality.reach(), BALANCED_REACH);
    }

    #[test]
    fn resolution_shrinks_before_reach_and_returns_only_with_room() {
        let mut quality = Quality::new(QualityMode::Automatic);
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
        let mut quality = Quality::new(QualityMode::Automatic);
        quality.toggle_upscaling();
        quality.observe(20.0, false, HERE);
        quality.observe(20.0, false, HERE);
        assert_eq!(quality.render_scale(), 1.0);
        assert!(quality.reach() < BALANCED_REACH);
    }

    #[test]
    fn next_visits_every_mode() {
        let visited = QualityMode::ALL.map(QualityMode::next);
        assert!(QualityMode::ALL.iter().all(|mode| visited.contains(mode)));
    }
}
