pub mod file;

pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [(Self, &'static str, &'static str)];

    fn entry(self) -> (&'static str, &'static str) {
        Self::ALL
            .iter()
            .find(|(value, _, _)| *value == self)
            .map_or(("", ""), |(_, key, label)| (key, label))
    }

    fn key(self) -> &'static str {
        self.entry().0
    }

    fn label(self) -> &'static str {
        self.entry().1
    }

    fn from_key(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, key, _)| *key == text)
            .map(|(value, _, _)| *value)
    }

    fn stepped(self, step: isize) -> Self {
        let position = Self::ALL.iter().position(|(value, _, _)| *value == self);
        let next = position.unwrap_or(0) as isize + step;
        Self::ALL[next.rem_euclid(Self::ALL.len() as isize) as usize].0
    }
}

macro_rules! choice {
    ($name:ident { $($value:ident => $key:literal, $label:literal;)+ }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name {
            $($value,)+
        }

        impl Choice for $name {
            const ALL: &'static [(Self, &'static str, &'static str)] =
                &[$((Self::$value, $key, $label),)+];
        }
    };
}

choice!(Profile {
    Performance => "performance", "Desempenho";
    Balanced => "balanced", "Equilibrado";
    Quality => "quality", "Qualidade";
    LightMaximum => "light_maximum", "Máximo leve";
    Maximum => "maximum", "Máximo realismo";
    Automatic => "automatic", "Automático";
});

choice!(Distance {
    Near => "near", "perto";
    Medium => "medium", "média";
    Far => "far", "longe";
    Farthest => "farthest", "muito longe";
});

choice!(Plants {
    Off => "off", "desligadas";
    Sparse => "sparse", "poucas, só perto";
    Normal => "normal", "normal";
    Dense => "dense", "muitas, até longe";
});

choice!(Shadows {
    Off => "off", "desligadas";
    Simple => "simple", "simples";
    Complete => "complete", "completas";
});

choice!(Sea {
    Simple => "simple", "simples";
    Complete => "complete", "completas";
});

choice!(Clouds {
    Off => "off", "desligadas";
    Simple => "simple", "simples";
    Normal => "normal", "normais";
    Complete => "complete", "completas";
});

choice!(Facades {
    Off => "off", "desligadas";
    Simple => "simple", "só fachadas";
    Complete => "complete", "com relevo e interiores";
});

choice!(Names {
    Off => "off", "desligados";
    Main => "main", "principais";
    All => "all", "todos";
});

choice!(Overlay {
    Complete => "complete", "completas";
    Short => "short", "curtas";
    Hidden => "hidden", "ocultas";
});

pub const RENDER_SCALES: [u32; 6] = [50, 59, 67, 77, 85, 100];
pub const TARGET_RATES: [u32; 4] = [24, 30, 45, 60];
pub const TEXT_SIZES: [u32; 4] = [90, 100, 125, 150];
pub const SOUND_VOLUMES: [u32; 5] = [0, 15, 35, 60, 100];
pub const DEFAULT_SOUND_VOLUME: u32 = 35;
pub const RATE_LIMITS: [u32; 5] = [0, 30, 45, 60, 120];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Graphics {
    pub automatic: bool,
    pub render_scale: u32,
    pub upscales: bool,
    pub view: Distance,
    pub trees: bool,
    pub tree_distance: Distance,
    pub plants: Plants,
    pub shadows: Shadows,
    pub occlusion: bool,
    pub sea: Sea,
    pub clouds: Clouds,
    pub physical_sky: bool,
    pub facades: Facades,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub graphics: Graphics,
    pub target_rate: u32,
    pub names: Names,
    pub overlay: Overlay,
    pub text_size: u32,
    pub sound_volume: u32,
    pub rate_limit: u32,
    pub vsync: bool,
    pub suggestion_dismissed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundPlants {
    pub density: f64,
    pub reach: f64,
}

impl Distance {
    pub fn reach(self) -> f64 {
        match self {
            Self::Near => 0.5,
            Self::Medium => 1.0,
            Self::Far => 1.5,
            Self::Farthest => 2.0,
        }
    }

    pub fn nearest_to(reach: f64) -> Self {
        Self::ALL
            .iter()
            .map(|(distance, _, _)| *distance)
            .min_by(|a, b| {
                (a.reach() - reach)
                    .abs()
                    .total_cmp(&(b.reach() - reach).abs())
            })
            .unwrap_or(Self::Medium)
    }
}

impl Plants {
    pub fn ground_plants(self) -> GroundPlants {
        let (density, reach) = match self {
            Self::Off => (0.0, 0.0),
            Self::Sparse => (0.35, 0.6),
            Self::Normal => (1.0, 1.0),
            Self::Dense => (1.5, 1.25),
        };
        GroundPlants { density, reach }
    }
}

impl Graphics {
    pub fn preset(profile: Profile) -> Self {
        let quality = Self {
            automatic: false,
            render_scale: 100,
            upscales: true,
            view: Distance::Far,
            trees: true,
            tree_distance: Distance::Far,
            plants: Plants::Normal,
            shadows: Shadows::Complete,
            occlusion: true,
            sea: Sea::Complete,
            clouds: Clouds::Normal,
            physical_sky: true,
            facades: Facades::Complete,
        };
        let maximum = Self {
            clouds: Clouds::Complete,
            view: Distance::Farthest,
            tree_distance: Distance::Farthest,
            plants: Plants::Dense,
            ..quality
        };
        match profile {
            Profile::Performance => Self {
                render_scale: 67,
                view: Distance::Near,
                tree_distance: Distance::Near,
                plants: Plants::Sparse,
                shadows: Shadows::Simple,
                occlusion: false,
                sea: Sea::Simple,
                clouds: Clouds::Simple,
                facades: Facades::Simple,
                ..quality
            },
            Profile::Balanced => Self {
                render_scale: 77,
                view: Distance::Medium,
                tree_distance: Distance::Medium,
                ..quality
            },
            Profile::Quality => quality,
            Profile::Maximum => maximum,
            Profile::LightMaximum => Self {
                render_scale: 77,
                ..maximum
            },
            Profile::Automatic => Self {
                automatic: true,
                ..quality
            },
        }
    }

    pub fn tree_reach(&self, view_reach: f64) -> f64 {
        let share = self.tree_distance.reach() / self.view.reach();
        (view_reach * share).min(Distance::Farthest.reach())
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            graphics: Graphics::preset(Profile::Quality),
            target_rate: TARGET_RATES[0],
            names: Names::All,
            overlay: Overlay::Complete,
            text_size: 100,
            sound_volume: DEFAULT_SOUND_VOLUME,
            rate_limit: 0,
            vsync: true,
            suggestion_dismissed: false,
        }
    }
}

impl Settings {
    pub fn profile(&self) -> Option<Profile> {
        Profile::ALL
            .iter()
            .map(|(profile, _, _)| *profile)
            .find(|profile| Graphics::preset(*profile) == self.graphics)
    }

    pub fn profile_name(&self) -> &'static str {
        self.profile().map_or("Personalizado", Profile::label)
    }

    pub fn apply(&mut self, profile: Profile) {
        self.graphics = Graphics::preset(profile);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_profile_is_recognised_after_being_applied() {
        for (profile, _, _) in Profile::ALL {
            let mut settings = Settings::default();
            settings.apply(*profile);
            assert_eq!(settings.profile(), Some(*profile));
        }
    }

    #[test]
    fn a_change_by_hand_makes_the_profile_custom() {
        let mut settings = Settings::default();
        settings.graphics.clouds = Clouds::Off;
        assert_eq!(settings.profile(), None);
        assert_eq!(settings.profile_name(), "Personalizado");
        settings.graphics.clouds = Clouds::Normal;
        assert_eq!(settings.profile(), Some(Profile::Quality));
    }

    #[test]
    fn preferences_of_the_screen_keep_the_profile() {
        let settings = Settings {
            names: Names::Off,
            text_size: 150,
            sound_volume: DEFAULT_SOUND_VOLUME,
            vsync: false,
            ..Settings::default()
        };
        assert_eq!(settings.profile(), Some(Profile::Quality));
    }

    #[test]
    fn the_default_never_lowers_the_detail() {
        let graphics = Settings::default().graphics;
        assert!(!graphics.automatic);
        assert_eq!(graphics.render_scale, 100);
        assert!(graphics.view.reach() >= 1.5);
        assert!(graphics.trees && graphics.occlusion && graphics.physical_sky);
        assert_eq!(graphics.shadows, Shadows::Complete);
        assert_eq!(graphics.facades, Facades::Complete);
        assert_ne!(graphics.clouds, Clouds::Off);
    }

    #[test]
    fn the_light_of_the_sky_is_natural_in_every_profile() {
        for (profile, _, _) in Profile::ALL {
            assert!(Graphics::preset(*profile).physical_sky);
        }
    }

    #[test]
    fn the_maximum_is_never_lightened() {
        let maximum = Graphics::preset(Profile::Maximum);
        assert_eq!(maximum.render_scale, 100);
        assert_eq!(maximum.clouds, Clouds::Complete);
        let light = Graphics::preset(Profile::LightMaximum);
        let restored = Graphics {
            render_scale: maximum.render_scale,
            ..light
        };
        assert_eq!(restored, maximum);
    }

    #[test]
    fn trees_follow_the_view_in_their_own_proportion() {
        let mut graphics = Graphics::preset(Profile::Quality);
        assert_eq!(graphics.tree_reach(1.5), 1.5);
        graphics.tree_distance = Distance::Near;
        assert_eq!(graphics.tree_reach(1.5), 0.5);
        assert_eq!(graphics.tree_reach(0.75), 0.25);
    }
}
