use crate::format;
use crate::settings::{
    Choice, Clouds, Distance, Facades, Names, Overlay, Plants, Profile, RATE_LIMITS, RENDER_SCALES,
    SOUND_VOLUMES, Sea, Settings, Shadows, TARGET_RATES, TEXT_SIZES,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    TargetRate,
    RenderScale,
    View,
    Shadows,
    Occlusion,
    PhysicalSky,
    Clouds,
    Sea,
    Trees,
    Plants,
    Facades,
    Names,
    Overlay,
    TextSize,
    Sound,
    RateLimit,
    Vsync,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    Heading(&'static str),
    Profiles,
    Option(Setting),
    Restore,
    Close,
}

pub const LINES: [Line; 26] = [
    Line::Heading("Perfil"),
    Line::Profiles,
    Line::Option(Setting::TargetRate),
    Line::Heading("Imagem"),
    Line::Option(Setting::RenderScale),
    Line::Option(Setting::View),
    Line::Option(Setting::Shadows),
    Line::Option(Setting::Occlusion),
    Line::Option(Setting::PhysicalSky),
    Line::Option(Setting::Clouds),
    Line::Option(Setting::Sea),
    Line::Heading("Cidade e natureza"),
    Line::Option(Setting::Trees),
    Line::Option(Setting::Plants),
    Line::Option(Setting::Facades),
    Line::Heading("Tela e leitura"),
    Line::Option(Setting::Names),
    Line::Option(Setting::Overlay),
    Line::Option(Setting::TextSize),
    Line::Option(Setting::RateLimit),
    Line::Option(Setting::Vsync),
    Line::Heading("Som"),
    Line::Option(Setting::Sound),
    Line::Heading("Outros"),
    Line::Restore,
    Line::Close,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Line(usize),
    Step(usize, isize),
    Profile(Profile),
    Frame,
}

#[derive(Debug, PartialEq)]
pub struct SettingsPanel {
    pub selected: usize,
    pub first_shown: usize,
}

impl Default for SettingsPanel {
    fn default() -> Self {
        Self {
            selected: 1,
            first_shown: 0,
        }
    }
}

impl Line {
    pub fn is_selectable(self) -> bool {
        !matches!(self, Self::Heading(_))
    }
}

impl SettingsPanel {
    pub fn move_selection(&mut self, step: isize) {
        let selectable: Vec<usize> = (0..LINES.len())
            .filter(|index| LINES[*index].is_selectable())
            .collect();
        let position = selectable
            .iter()
            .position(|index| *index == self.selected)
            .unwrap_or(0) as isize;
        let next = (position + step).rem_euclid(selectable.len() as isize);
        self.selected = selectable[next as usize];
    }

    pub fn show(&mut self, shown: usize) {
        let above = if self.selected > 0 && !LINES[self.selected - 1].is_selectable() {
            self.selected - 1
        } else {
            self.selected
        };
        if above < self.first_shown {
            self.first_shown = above;
        }
        if self.selected >= self.first_shown + shown {
            self.first_shown = self.selected + 1 - shown;
        }
        self.first_shown = self.first_shown.min(LINES.len().saturating_sub(shown));
    }
}

pub fn stepped_number(value: u32, allowed: &[u32], step: isize) -> u32 {
    let position = allowed
        .iter()
        .position(|known| *known >= value)
        .unwrap_or(allowed.len() - 1) as isize;
    allowed[(position + step).rem_euclid(allowed.len() as isize) as usize]
}

fn switched(is_on: bool, ending: &str) -> String {
    let state = if is_on { "ligad" } else { "desligad" };
    format!("{state}{ending}")
}

impl Setting {
    pub fn changes_graphics(self) -> bool {
        !matches!(
            self,
            Self::TargetRate
                | Self::Names
                | Self::Overlay
                | Self::TextSize
                | Self::Sound
                | Self::RateLimit
                | Self::Vsync
        )
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::TargetRate => "FPS mínimo do Automático",
            Self::RenderScale => "Resolução da cena",
            Self::View => "Distância de visão",
            Self::Shadows => "Sombras",
            Self::Occlusion => "Oclusão ambiente",
            Self::PhysicalSky => "Céu físico",
            Self::Clouds => "Nuvens",
            Self::Sea => "Ondas do mar",
            Self::Trees => "Árvores",
            Self::Plants => "Plantas do chão",
            Self::Facades => "Fachadas ilustrativas",
            Self::Names => "Nomes de lugares",
            Self::Overlay => "Informações na tela",
            Self::TextSize => "Tamanho do texto",
            Self::Sound => "Som ambiente",
            Self::RateLimit => "Limite de FPS",
            Self::Vsync => "Sincronia vertical",
        }
    }

    pub fn weight(self) -> &'static str {
        match self {
            Self::RenderScale
            | Self::View
            | Self::Shadows
            | Self::Clouds
            | Self::Facades
            | Self::Trees
            | Self::Plants => "pesado",
            Self::Occlusion | Self::PhysicalSky | Self::Sea => "médio",
            _ => "leve",
        }
    }

    pub fn explanation(self) -> &'static str {
        match self {
            Self::TargetRate => {
                "Só vale no perfil Automático: ele reduz distância e resolução para não ficar abaixo deste número de quadros por segundo."
            }
            Self::RenderScale => {
                "Abaixo de 100% a cena é desenhada menor e ampliada (FSR). Fica mais rápido e um pouco menos nítido."
            }
            Self::View => {
                "Até onde prédios, ruas e detalhes aparecem. Longe mostra mais cidade e pede mais da placa de vídeo."
            }
            Self::Shadows => {
                "Sombras do Sol. Simples: só de prédios e monumentos. Completas: também de árvores e do relevo, com borda suave."
            }
            Self::Occlusion => {
                "Escurece cantos e pés de parede, onde a luz do céu chega menos. Dá volume aos prédios."
            }
            Self::PhysicalSky => {
                "Cor do céu e da neblina calculada pela física do ar, conforme a altura do Sol."
            }
            Self::Clouds => {
                "Nuvens com volume, na altura, na quantidade e no vento da previsão. Completas têm mais detalhe e pesam bastante."
            }
            Self::Sea => {
                "Simples: ondulação leve. Completas: ondas e espuma calculadas a partir do vento."
            }
            Self::Trees => "Até que distância as árvores são desenhadas.",
            Self::Plants => {
                "Quantidade e distância do capim, dos arbustos e das plantas rasteiras."
            }
            Self::Facades => {
                "Janelas, portas e sacadas com profundidade perto da câmera. São ilustrativas: a fachada real é desconhecida."
            }
            Self::Names => {
                "Principais: cidades, mar, rios e pontos conhecidos. Todos: também ruas e bairros."
            }
            Self::Overlay => {
                "Textos sobre o mapa. Ocultas deixa só o botão de configurações e os avisos."
            }
            Self::TextSize => "Aumenta ou diminui as letras da tela.",
            Self::Sound => "Volume do mar, do vento, da chuva, dos pássaros e da cidade.",
            Self::RateLimit => {
                "Máximo de quadros por segundo. Um limite menor esquenta e gasta menos o computador."
            }
            Self::Vsync => "Acompanha a tela do monitor e evita cortes na imagem ao girar.",
        }
    }

    pub fn value(self, settings: &Settings) -> String {
        let graphics = &settings.graphics;
        match self {
            Self::TargetRate => format!("{} FPS", settings.target_rate),
            Self::RenderScale => {
                let percent = if graphics.upscales {
                    graphics.render_scale
                } else {
                    100
                };
                format!("{percent}%")
            }
            Self::View => graphics.view.label().to_owned(),
            Self::Shadows => graphics.shadows.label().to_owned(),
            Self::Occlusion => switched(graphics.occlusion, "a"),
            Self::PhysicalSky => switched(graphics.physical_sky, "o"),
            Self::Clouds => graphics.clouds.label().to_owned(),
            Self::Sea => graphics.sea.label().to_owned(),
            Self::Trees if !graphics.trees => "desligadas".to_owned(),
            Self::Trees => graphics.tree_distance.label().to_owned(),
            Self::Plants => graphics.plants.label().to_owned(),
            Self::Facades => graphics.facades.label().to_owned(),
            Self::Names => settings.names.label().to_owned(),
            Self::Overlay => settings.overlay.label().to_owned(),
            Self::TextSize => format!("{}%", settings.text_size),
            Self::Sound if settings.sound_volume == 0 => "desligado".to_owned(),
            Self::Sound => format!("{}%", settings.sound_volume),
            Self::RateLimit if settings.rate_limit == 0 => "sem limite".to_owned(),
            Self::RateLimit => {
                format!("{} FPS", format::number(f64::from(settings.rate_limit), 0))
            }
            Self::Vsync => switched(settings.vsync, "a"),
        }
    }

    pub fn step(self, settings: &mut Settings, step: isize) {
        let graphics = &mut settings.graphics;
        match self {
            Self::TargetRate => {
                settings.target_rate = stepped_number(settings.target_rate, &TARGET_RATES, step);
            }
            Self::RenderScale => {
                let current = if graphics.upscales {
                    graphics.render_scale
                } else {
                    100
                };
                graphics.render_scale = stepped_number(current, &RENDER_SCALES, step);
                graphics.upscales = true;
            }
            Self::View => graphics.view = graphics.view.stepped(step),
            Self::Shadows => graphics.shadows = Shadows::stepped(graphics.shadows, step),
            Self::Occlusion => graphics.occlusion = !graphics.occlusion,
            Self::PhysicalSky => graphics.physical_sky = !graphics.physical_sky,
            Self::Clouds => graphics.clouds = Clouds::stepped(graphics.clouds, step),
            Self::Sea => graphics.sea = Sea::stepped(graphics.sea, step),
            Self::Trees => {
                let choices = Distance::ALL.len() as isize + 1;
                let current = if graphics.trees {
                    Distance::ALL
                        .iter()
                        .position(|(distance, _, _)| *distance == graphics.tree_distance)
                        .map_or(0, |index| index as isize + 1)
                } else {
                    0
                };
                let next = (current + step).rem_euclid(choices);
                graphics.trees = next > 0;
                if next > 0 {
                    graphics.tree_distance = Distance::ALL[next as usize - 1].0;
                }
            }
            Self::Plants => graphics.plants = Plants::stepped(graphics.plants, step),
            Self::Facades => graphics.facades = Facades::stepped(graphics.facades, step),
            Self::Names => settings.names = Names::stepped(settings.names, step),
            Self::Overlay => settings.overlay = Overlay::stepped(settings.overlay, step),
            Self::TextSize => {
                settings.text_size = stepped_number(settings.text_size, &TEXT_SIZES, step);
            }
            Self::Sound => {
                settings.sound_volume = stepped_number(settings.sound_volume, &SOUND_VOLUMES, step);
            }
            Self::RateLimit => {
                settings.rate_limit = stepped_number(settings.rate_limit, &RATE_LIMITS, step);
            }
            Self::Vsync => settings.vsync = !settings.vsync,
        }
    }
}

pub fn profile_explanation(profile: Option<Profile>) -> &'static str {
    match profile {
        Some(Profile::Performance) => {
            "Desempenho: menos distância e menos detalhe, para o mapa andar mais solto. A luz continua natural."
        }
        Some(Profile::Balanced) => {
            "Equilibrado: distância média e resolução de 77%, com todos os efeitos."
        }
        Some(Profile::Quality) => {
            "Qualidade: resolução total, longe e com todos os efeitos. Nada é reduzido sozinho."
        }
        Some(Profile::LightMaximum) => {
            "Máximo leve: tudo o que o Máximo mostra, para computadores comuns. A cena é desenhada em 77% e ampliada, um pouco menos nítida."
        }
        Some(Profile::Maximum) => {
            "Máximo realismo: tudo no máximo. Pode ficar lento em computadores comuns."
        }
        Some(Profile::Automatic) => {
            "Automático: ajusta distância e resolução sozinho para manter o FPS mínimo escolhido."
        }
        None => "Personalizado: opções escolhidas uma a uma. Nada é reduzido sozinho.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_setting() -> impl Iterator<Item = Setting> {
        LINES.into_iter().filter_map(|line| match line {
            Line::Option(setting) => Some(setting),
            _ => None,
        })
    }

    #[test]
    fn every_option_changes_and_comes_back() {
        for setting in every_setting() {
            let mut settings = Settings::default();
            setting.step(&mut settings, 1);
            assert_ne!(settings, Settings::default(), "{setting:?}");
            setting.step(&mut settings, -1);
            assert_eq!(
                settings.graphics,
                Settings::default().graphics,
                "{setting:?}"
            );
        }
    }

    #[test]
    fn only_graphics_options_touch_the_profile() {
        for setting in every_setting() {
            let mut settings = Settings::default();
            setting.step(&mut settings, 1);
            assert_eq!(
                settings.profile() != Some(Profile::Quality),
                setting.changes_graphics(),
                "{setting:?}"
            );
        }
    }

    #[test]
    fn trees_cycle_through_off_and_every_distance() {
        let mut settings = Settings::default();
        let seen: Vec<String> = (0..5)
            .map(|_| {
                Setting::Trees.step(&mut settings, 1);
                Setting::Trees.value(&settings)
            })
            .collect();
        assert_eq!(
            seen,
            ["muito longe", "desligadas", "perto", "média", "longe"]
        );
    }

    #[test]
    fn the_selection_skips_headings_and_stays_on_screen() {
        let mut panel = SettingsPanel::default();
        for _ in 0..60 {
            panel.move_selection(1);
            panel.show(8);
            assert!(LINES[panel.selected].is_selectable());
            assert!((panel.first_shown..panel.first_shown + 8).contains(&panel.selected));
        }
        panel.move_selection(-1);
        assert!(LINES[panel.selected].is_selectable());
    }
}
