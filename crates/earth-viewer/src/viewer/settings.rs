use earth_core::vegetation::VegetationStore;
use glam::DVec3;

use super::{Rect, Viewer};
use crate::layers::clouds::CloudDetail;
use crate::layers::facade_quality::{FacadeLevel, FacadeQuality};
use crate::layers::vegetation::TreeCluster;
use crate::menu::{Menu, MenuKind, MenuState};
use crate::quality::{Quality, Wanted};
use crate::settings::file::Store;
use crate::settings::{
    Clouds, DEFAULT_SOUND_VOLUME, Distance, Facades, GroundPlants, Names, Profile, SOUND_VOLUMES,
    Sea, Settings, Shadows,
};
use crate::settings_panel::{Hit, Key, LINES, Line, Setting, SettingsPanel, stepped_number};
use crate::sound::SoundSettings;
use crate::tile_stream::TileStream;
use crate::tile_stream::casters::Casters;

const VERY_LOW_RATE: f64 = 15.0;
const SLOW_WINDOWS_TO_SUGGEST: u32 = 20;
const SOFT_SHADOW_REACH: f64 = 1.0;
const HARD_SHADOW_REACH: f64 = 0.5;
const NO_INTERIOR_REACH: f64 = 0.001;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Button {
    OpenSettings,
    Walk,
    ToggleClouds,
    DismissSuggestion,
}

pub struct SettingsUi {
    pub panel: Option<SettingsPanel>,
    pub dpi_scale: f64,
    pub(super) hits: Vec<(Rect, Hit)>,
    pub(super) buttons: Vec<(Rect, Button)>,
    slow_windows: u32,
    shadows_before: Shadows,
    clouds_before: Clouds,
    facades_before: Facades,
    names_before: Names,
}

impl Default for SettingsUi {
    fn default() -> Self {
        Self {
            panel: None,
            dpi_scale: 1.0,
            hits: Vec::new(),
            buttons: Vec::new(),
            slow_windows: 0,
            shadows_before: Shadows::Complete,
            clouds_before: Clouds::Normal,
            facades_before: Facades::Complete,
            names_before: Names::All,
        }
    }
}

impl SettingsUi {
    pub(super) fn suggests_lighter(&self) -> bool {
        self.slow_windows >= SLOW_WINDOWS_TO_SUGGEST
    }

    fn watch(&mut self, rate: f64, settings: &Settings) {
        let can_suggest = !settings.suggestion_dismissed
            && !settings.graphics.automatic
            && settings.profile() != Some(Profile::Performance);
        if !can_suggest {
            self.slow_windows = 0;
        } else if rate < VERY_LOW_RATE {
            self.slow_windows += 1;
        } else if !self.suggests_lighter() {
            self.slow_windows = 0;
        }
    }
}

pub(super) fn tree_casters(
    trees: &TileStream<VegetationStore>,
    is_shown: bool,
    eye: DVec3,
    range_m: f64,
) -> Casters<'_, TreeCluster> {
    if is_shown {
        trees.casters(eye, range_m)
    } else {
        Casters {
            blocks: Vec::new(),
            signature: 0,
        }
    }
}

impl Viewer {
    pub fn load_settings(&mut self, store: Store) {
        self.quality = Quality::new(Wanted::from(&store.current));
        self.notice.clone_from(&store.warning);
        if let Some(warning) = &store.warning {
            eprintln!("{warning}");
        }
        self.settings = store;
        self.apply_settings();
    }

    pub(super) fn apply_settings(&mut self) {
        let settings = &self.settings.current;
        self.quality.follow(Wanted::from(settings));
        self.text_scale = self.ui.dpi_scale * f64::from(settings.text_size) / 100.0;
    }

    pub fn ground_plants(&self) -> GroundPlants {
        self.settings.current.graphics.plants.ground_plants()
    }

    pub(super) fn watch_rate(&mut self, frames_per_second: f64) {
        self.ui.watch(frames_per_second, &self.settings.current);
    }

    pub(super) fn menu_state(&self) -> MenuState {
        MenuState {
            mode: self.camera.mode(),
            uses_real_sun: self.uses_real_sun,
            inverts_mouse: self.inverts_mouse,
            shows_sea: self.shows_sea,
            shows_buildings: self.shows_buildings,
            shows_streets: self.shows_streets,
            shows_vegetation: self.settings.current.graphics.trees,
            shows_occlusion: self.settings.current.graphics.occlusion,
            shows_shadows: self.settings.current.graphics.shadows != Shadows::Off,
            shows_facades: self.facade_detail().0,
            shows_names: self.settings.current.names != Names::Off,
            shows_clouds: self.settings.current.graphics.clouds != Clouds::Off,
            shows_snow: self.shows_snow,
            shows_physical_sky: self.settings.current.graphics.physical_sky,
            shows_waves: self.settings.current.graphics.sea == Sea::Complete,
            sound: SoundSettings::at(self.settings.current.sound_volume),
            shows_credits: self.shows_credits,
            turns_earth: self.turns_earth,
            profile: self.settings.current.profile_name(),
            upscales: self.settings.current.graphics.upscales,
            shows_orbits: self.shows_orbits,
            exaggeration: self.exaggeration,
            is_live: self.clock.is_live(),
        }
    }

    pub fn scroll_settings(&mut self, notches: f64) {
        let key = if notches > 0.0 { Key::Up } else { Key::Down };
        for _ in 0..notches.abs() as usize {
            self.press_settings_key(key);
        }
    }

    pub fn open_settings(&mut self) {
        self.menu = None;
        self.notice = None;
        self.ui.slow_windows = 0;
        self.ui.panel = Some(SettingsPanel::default());
    }

    pub fn toggle_settings(&mut self) {
        if self.ui.panel.is_some() {
            self.ui.panel = None;
        } else {
            self.open_settings();
        }
    }

    pub fn open_main_menu(&mut self) {
        self.ui.panel = None;
        self.menu = Some(Menu::open(MenuKind::Main));
    }

    fn freeze_automatic(&mut self) {
        if !self.settings.current.graphics.automatic {
            return;
        }
        let view = Distance::nearest_to(self.quality.reach());
        let scale = (self.quality.render_scale() * 100.0).round() as u32;
        self.settings.change(|settings| {
            let graphics = &mut settings.graphics;
            graphics.automatic = false;
            graphics.view = view;
            graphics.tree_distance = view;
            graphics.render_scale = scale;
        });
    }

    fn change_setting(&mut self, setting: Setting, step: isize) {
        if setting.changes_graphics() {
            self.freeze_automatic();
        }
        if setting == Setting::RenderScale {
            self.quality.pin_scale(None);
        }
        let trees_before = self.settings.current.graphics.tree_distance;
        self.settings
            .change(|settings| setting.step(settings, step));
        if self.settings.current.graphics.tree_distance.reach() < trees_before.reach() {
            self.quality.release();
        }
        self.apply_settings();
    }

    pub(super) fn change_graphics(&mut self, change: impl FnOnce(&mut Settings)) {
        self.freeze_automatic();
        self.settings.change(change);
        self.apply_settings();
    }

    pub(super) fn choose_profile(&mut self, profile: Profile) {
        self.quality.pin_scale(None);
        self.settings.choose(profile);
        self.apply_settings();
    }

    pub(super) fn cycle_profile(&mut self) {
        use crate::settings::Choice;
        let next = self
            .settings
            .current
            .profile()
            .map_or(Profile::Quality, |profile| profile.stepped(1));
        self.choose_profile(next);
    }

    pub(super) fn toggle_upscaling(&mut self) {
        self.quality.pin_scale(None);
        self.change_graphics(|settings| {
            settings.graphics.upscales = !settings.graphics.upscales;
        });
    }

    pub(super) fn toggle_trees(&mut self) {
        self.change_graphics(|settings| settings.graphics.trees = !settings.graphics.trees);
    }

    pub(super) fn toggle_shadows(&mut self) {
        let current = self.settings.current.graphics.shadows;
        let next = if current == Shadows::Off {
            self.ui.shadows_before
        } else {
            self.ui.shadows_before = current;
            Shadows::Off
        };
        self.change_graphics(|settings| settings.graphics.shadows = next);
    }

    pub(super) fn toggle_facades(&mut self) {
        let current = self.settings.current.graphics.facades;
        let next = if current == Facades::Off {
            self.ui.facades_before
        } else {
            self.ui.facades_before = current;
            Facades::Off
        };
        self.change_graphics(|settings| settings.graphics.facades = next);
    }

    pub(super) fn toggle_occlusion(&mut self) {
        self.change_graphics(|settings| {
            settings.graphics.occlusion = !settings.graphics.occlusion;
        });
    }

    pub(super) fn cloud_detail(&self) -> Option<CloudDetail> {
        match self.settings.current.graphics.clouds {
            Clouds::Off => None,
            Clouds::Simple => Some(CloudDetail::Simple),
            Clouds::Normal => Some(CloudDetail::Normal),
            Clouds::Complete => Some(CloudDetail::Complete),
        }
    }

    pub(super) fn toggle_clouds(&mut self) {
        let shown = self.settings.current.graphics.clouds;
        let next = if shown == Clouds::Off {
            self.ui.clouds_before
        } else {
            self.ui.clouds_before = shown;
            Clouds::Off
        };
        self.change_graphics(|settings| settings.graphics.clouds = next);
    }

    pub(super) fn toggle_physical_sky(&mut self) {
        self.change_graphics(|settings| {
            settings.graphics.physical_sky = !settings.graphics.physical_sky;
        });
    }

    pub(super) fn toggle_waves(&mut self) {
        self.change_graphics(|settings| {
            settings.graphics.sea = if settings.graphics.sea == Sea::Complete {
                Sea::Simple
            } else {
                Sea::Complete
            };
        });
    }

    pub(super) fn toggle_sound(&mut self) {
        self.settings.change(|settings| {
            settings.sound_volume = match settings.sound_volume {
                0 => DEFAULT_SOUND_VOLUME,
                _ => 0,
            };
        });
    }

    pub(super) fn cycle_volume(&mut self) {
        self.settings.change(|settings| {
            settings.sound_volume = stepped_number(settings.sound_volume, &SOUND_VOLUMES[1..], 1);
        });
    }

    pub(super) fn toggle_names(&mut self) {
        let current = self.settings.current.names;
        let next = if current == Names::Off {
            self.ui.names_before
        } else {
            self.ui.names_before = current;
            Names::Off
        };
        self.settings.change(|settings| settings.names = next);
    }

    pub fn press_settings_key(&mut self, key: Key) {
        let Some(panel) = &mut self.ui.panel else {
            return;
        };
        let line = LINES[panel.selected];
        match key {
            Key::Up => panel.move_selection(-1),
            Key::Down => panel.move_selection(1),
            Key::Close => self.ui.panel = None,
            Key::Left => self.act_on(line, -1),
            Key::Right => self.act_on(line, 1),
            Key::Confirm => match line {
                Line::Restore => {
                    self.quality.pin_scale(None);
                    self.settings.restore_default();
                    self.apply_settings();
                }
                Line::Close => self.ui.panel = None,
                _ => self.act_on(line, 1),
            },
        }
    }

    fn act_on(&mut self, line: Line, step: isize) {
        match line {
            Line::Profiles => {
                use crate::settings::Choice;
                let next = self
                    .settings
                    .current
                    .profile()
                    .map_or(Profile::Quality, |profile| profile.stepped(step));
                self.choose_profile(next);
            }
            Line::Option(setting) => self.change_setting(setting, step),
            Line::Heading(_) | Line::Restore | Line::Close => {}
        }
    }

    fn hit_under_cursor(&self) -> Option<Hit> {
        let (x, y) = self.cursor;
        self.ui
            .hits
            .iter()
            .find(|(area, _)| area.contains(x, y))
            .map(|(_, hit)| *hit)
    }

    pub fn hover_settings(&mut self) {
        let hit = self.hit_under_cursor();
        if let Some(panel) = &mut self.ui.panel
            && let Some(Hit::Line(index) | Hit::Step(index, _)) = hit
        {
            panel.selected = index;
        }
    }

    pub fn click_settings(&mut self) {
        let hit = self.hit_under_cursor();
        let Some(panel) = &mut self.ui.panel else {
            return;
        };
        match hit {
            Some(Hit::Line(index)) => {
                panel.selected = index;
                self.press_settings_key(Key::Confirm);
            }
            Some(Hit::Step(index, step)) => {
                panel.selected = index;
                self.act_on(LINES[index], step);
            }
            Some(Hit::Profile(profile)) => self.choose_profile(profile),
            Some(Hit::Frame) => {}
            None => self.ui.panel = None,
        }
    }

    pub fn click_button(&mut self) -> bool {
        let (x, y) = self.cursor;
        let clicked = self
            .ui
            .buttons
            .iter()
            .find(|(area, _)| area.contains(x, y))
            .map(|(_, button)| *button);
        match clicked {
            Some(Button::OpenSettings) => self.open_settings(),
            Some(Button::Walk) => self.toggle_walking(),
            Some(Button::ToggleClouds) => self.toggle_clouds(),
            Some(Button::DismissSuggestion) => {
                self.ui.slow_windows = 0;
                self.settings
                    .change(|settings| settings.suggestion_dismissed = true);
            }
            None => return false,
        }
        true
    }

    pub(super) fn shadow_reach(&self) -> Option<(f64, bool)> {
        match self.settings.current.graphics.shadows {
            Shadows::Off => None,
            Shadows::Simple => Some((HARD_SHADOW_REACH, false)),
            Shadows::Complete => Some((self.quality.reach().max(SOFT_SHADOW_REACH), true)),
        }
    }

    pub(super) fn facade_detail(&self) -> (bool, f64) {
        match self.settings.current.graphics.facades {
            Facades::Off => (false, self.quality.reach()),
            Facades::Simple => (true, NO_INTERIOR_REACH),
            Facades::Complete => (true, self.quality.reach()),
        }
    }

    pub(super) fn facade_quality(&self, reach: f64) -> FacadeQuality {
        match self.settings.current.graphics.facades {
            Facades::Complete => FacadeQuality::for_reach(reach),
            Facades::Off | Facades::Simple => FacadeQuality::of(FacadeLevel::Simple, reach),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slow(ui: &mut SettingsUi, settings: &Settings, windows: u32) {
        for _ in 0..windows {
            ui.watch(8.0, settings);
        }
    }

    #[test]
    fn suggests_only_after_staying_very_slow_in_a_manual_profile() {
        let settings = Settings::default();
        let mut ui = SettingsUi::default();
        slow(&mut ui, &settings, SLOW_WINDOWS_TO_SUGGEST - 1);
        ui.watch(30.0, &settings);
        slow(&mut ui, &settings, SLOW_WINDOWS_TO_SUGGEST - 1);
        assert!(!ui.suggests_lighter());
        ui.watch(8.0, &settings);
        assert!(ui.suggests_lighter());
    }

    #[test]
    fn never_suggests_in_automatic_in_performance_or_after_dismissed() {
        let mut automatic = Settings::default();
        automatic.apply(Profile::Automatic);
        let mut performance = Settings::default();
        performance.apply(Profile::Performance);
        let dismissed = Settings {
            suggestion_dismissed: true,
            ..Settings::default()
        };
        for settings in [automatic, performance, dismissed] {
            let mut ui = SettingsUi::default();
            slow(&mut ui, &settings, 100);
            assert!(!ui.suggests_lighter());
        }
    }
}
