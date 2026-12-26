use earth_core::search::{Found, normalize};
use earth_core::solar::Body;

use crate::body_style;
use crate::camera::{CameraMode, Sight};
use crate::helicopter::TOUR_NAME;
use crate::places::{Place, matches, search};
use crate::search::RESULT_LIMIT;
use crate::sound::SoundSettings;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuKind {
    Main,
    Places,
}

#[derive(Clone, Copy, Debug)]
pub enum Action {
    OpenPlaces,
    OpenSettings,
    EnterMode(CameraMode),
    ToggleRealSun,
    ToggleSea,
    ToggleBuildings,
    ToggleStreets,
    ToggleVegetation,
    ToggleOcclusion,
    ToggleShadows,
    ToggleFacades,
    ToggleNames,
    ToggleClouds,
    ToggleSnow,
    TogglePhysicalSky,
    ToggleWaves,
    ToggleSound,
    CycleVolume,
    ToggleCredits,
    ToggleUpscaling,
    ToggleEarthTurning,
    CycleQuality,
    ToggleOrbits,
    CycleExaggeration,
    ReturnToNow,
    Reset,
    ToggleInvertedMouse,
    ShowSystem,
    TravelTo(Body),
    Visit(&'static Place),
    StartTour,
    Arrive(Sight),
}

pub struct Menu {
    pub kind: MenuKind,
    pub text: String,
    pub selected: usize,
    pub hits: Vec<Found>,
    pub note: Option<&'static str>,
}

pub struct MenuState {
    pub mode: CameraMode,
    pub uses_real_sun: bool,
    pub inverts_mouse: bool,
    pub shows_sea: bool,
    pub shows_buildings: bool,
    pub shows_streets: bool,
    pub shows_vegetation: bool,
    pub shows_occlusion: bool,
    pub shows_shadows: bool,
    pub shows_facades: bool,
    pub shows_names: bool,
    pub shows_clouds: bool,
    pub shows_snow: bool,
    pub shows_physical_sky: bool,
    pub shows_waves: bool,
    pub sound: SoundSettings,
    pub shows_credits: bool,
    pub turns_earth: bool,
    pub profile: &'static str,
    pub upscales: bool,
    pub shows_orbits: bool,
    pub exaggeration: f64,
    pub is_live: bool,
}

pub struct MenuItem {
    pub label: String,
    pub action: Action,
}

impl Menu {
    pub fn open(kind: MenuKind) -> Self {
        Self {
            kind,
            text: String::new(),
            selected: 0,
            hits: Vec::new(),
            note: None,
        }
    }

    pub fn title(&self) -> &'static str {
        match self.kind {
            MenuKind::Main => "Menu",
            MenuKind::Places => "Buscar lugar",
        }
    }

    pub fn items(&self, state: &MenuState) -> Vec<MenuItem> {
        match self.kind {
            MenuKind::Main => main_items(state),
            MenuKind::Places => self.place_items(),
        }
    }

    pub fn header(&self) -> Vec<String> {
        match self.kind {
            MenuKind::Main => vec![format!("{}  (setas, Enter, Esc)", self.title())],
            MenuKind::Places => {
                let is_empty = !self.text.trim().is_empty() && self.place_items().is_empty();
                let note = self
                    .note
                    .or(is_empty.then_some("Nenhum lugar encontrado"))
                    .unwrap_or("Digite um nome ou latitude e longitude");
                vec![format!("{}: {}_", self.title(), self.text), note.to_owned()]
            }
        }
    }

    fn place_items(&self) -> Vec<MenuItem> {
        let is_suggesting = self.text.trim().is_empty();
        let repeats_a_hit = |place: &Place| {
            self.hits
                .iter()
                .any(|hit| normalize(&hit.name) == normalize(place.name))
        };
        let suggestions: Vec<MenuItem> = search(&self.text)
            .into_iter()
            .filter(|place| !repeats_a_hit(place))
            .map(|place| item(place.name, Action::Visit(place)))
            .chain(matches(TOUR_NAME, &self.text).then(|| item(TOUR_NAME, Action::StartTour)))
            .collect();
        if is_suggesting {
            return suggestions;
        }
        let room = RESULT_LIMIT.saturating_sub(suggestions.len());
        self.hits
            .iter()
            .take(room)
            .map(|hit| item(&hit_label(hit), Action::Arrive(Sight::of(hit))))
            .chain(suggestions)
            .collect()
    }

    pub fn move_selection(&mut self, step: isize, count: usize) {
        if count > 0 {
            self.selected = (self.selected as isize + step).rem_euclid(count as isize) as usize;
        }
    }
}

fn item(label: &str, action: Action) -> MenuItem {
    MenuItem {
        label: label.to_owned(),
        action,
    }
}

fn hit_label(found: &Found) -> String {
    let word = found.kind.word();
    if found.region.is_empty() {
        format!("{} ({word})", found.name)
    } else {
        format!("{}, {} ({word})", found.name, found.region)
    }
}

fn switch(label: &str, is_on: bool, action: Action) -> MenuItem {
    let state = if is_on { "ligado" } else { "desligado" };
    item(&format!("{label}: {state}"), action)
}

pub fn mode_name(mode: CameraMode) -> &'static str {
    match mode {
        CameraMode::Orbit => "órbita",
        CameraMode::Free => "voo livre",
        CameraMode::Ground => "pessoa caminhando",
        CameraMode::Helicopter => "helicóptero",
        CameraMode::Car => "carro",
    }
}

fn main_items(state: &MenuState) -> Vec<MenuItem> {
    let mut items = vec![
        item("Buscar lugar (G)", Action::OpenPlaces),
        item("Configurações (F9)", Action::OpenSettings),
    ];
    for mode in [
        CameraMode::Orbit,
        CameraMode::Free,
        CameraMode::Ground,
        CameraMode::Helicopter,
        CameraMode::Car,
    ] {
        let mark = if mode == state.mode { " (atual)" } else { "" };
        let key = match mode {
            CameraMode::Ground => " (Enter)",
            CameraMode::Car => " (F10)",
            _ => "",
        };
        let label = format!("Câmera: {}{key}{mark}", mode_name(mode));
        items.push(item(&label, Action::EnterMode(mode)));
    }
    items.extend([
        switch(
            "Luz real do Sol (L)",
            state.uses_real_sun,
            Action::ToggleRealSun,
        ),
        switch("Superfície do mar (M)", state.shows_sea, Action::ToggleSea),
        switch(
            "Prédios (B)",
            state.shows_buildings,
            Action::ToggleBuildings,
        ),
        switch("Ruas (U)", state.shows_streets, Action::ToggleStreets),
        switch(
            "Árvores (Y)",
            state.shows_vegetation,
            Action::ToggleVegetation,
        ),
        switch(
            "Oclusão ambiente (F3)",
            state.shows_occlusion,
            Action::ToggleOcclusion,
        ),
        switch(
            "Sombras do Sol (X)",
            state.shows_shadows,
            Action::ToggleShadows,
        ),
        switch(
            "Fachadas ilustrativas (F4)",
            state.shows_facades,
            Action::ToggleFacades,
        ),
        switch("Nomes (I)", state.shows_names, Action::ToggleNames),
        switch("Nuvens (Z)", state.shows_clouds, Action::ToggleClouds),
        switch("Neve e gelo (H)", state.shows_snow, Action::ToggleSnow),
        switch(
            "Ondas e espuma (F6)",
            state.shows_waves,
            Action::ToggleWaves,
        ),
        switch(
            "Som ambiente (F7)",
            state.sound.enabled,
            Action::ToggleSound,
        ),
        item(
            &format!("Volume do som: {}% (F8 muda)", state.sound.percent()),
            Action::CycleVolume,
        ),
        switch(
            "Céu físico (F5)",
            state.shows_physical_sky,
            Action::TogglePhysicalSky,
        ),
        switch(
            "Terra girando vista do espaço",
            state.turns_earth,
            Action::ToggleEarthTurning,
        ),
        switch(
            "Linhas de órbita (O)",
            state.shows_orbits,
            Action::ToggleOrbits,
        ),
    ]);
    let heights = if state.exaggeration == 1.0 {
        "Alturas: reais (E aumenta)".to_owned()
    } else {
        format!("Alturas: aumentadas {}×, não reais (E)", state.exaggeration)
    };
    items.push(item(&heights, Action::CycleExaggeration));
    let quality = format!("Perfil: {} (Q muda)", state.profile);
    items.push(item(&quality, Action::CycleQuality));
    items.push(switch(
        "Fluidez por ampliação FSR (F2)",
        state.upscales,
        Action::ToggleUpscaling,
    ));
    if !state.is_live {
        items.push(item("Voltar para agora (N)", Action::ReturnToNow));
    }
    items.push(switch(
        "Inverter mouse",
        state.inverts_mouse,
        Action::ToggleInvertedMouse,
    ));
    items.push(switch(
        "Fontes e licenças (F1)",
        state.shows_credits,
        Action::ToggleCredits,
    ));
    items.push(item("Reiniciar (Backspace)", Action::Reset));
    items.push(item("Sistema solar (V)", Action::ShowSystem));
    items.extend(Body::ALL.map(|body| item(body_style::name(body), Action::TravelTo(body))));
    items
}
