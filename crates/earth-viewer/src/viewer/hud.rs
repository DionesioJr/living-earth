use earth_core::solar::{Body, MoonPhase, SolarSystem};
use earth_core::tide::TideCycle;
use earth_core::vegetation::{HeightOrigin, UNKNOWN_TREE_HEIGHT_M};

use super::{LABEL_SIZE, Rect, Viewer};
use crate::body_style;
use crate::camera::{CameraMode, Pose, stillness_among_stars};
use crate::format;
use crate::layers::upscaling;
use crate::layers::water::SeaState;
use crate::menu::{MenuKind, mode_name};
use crate::renderer::{Anchor, Label, Panel};
use crate::settings::{Names, Shadows};
use earth_core::geodesy::Geodetic;

pub(super) const TEXT_COLOR: [f32; 4] = [0.93, 0.96, 1.0, 1.0];
pub(super) const MUTED_COLOR: [f32; 4] = [0.70, 0.76, 0.84, 1.0];
pub(super) const WARNING_COLOR: [f32; 4] = [1.0, 0.75, 0.35, 1.0];
pub(super) const SELECTED_COLOR: [f32; 4] = [1.0, 0.88, 0.45, 1.0];
pub(super) const PANEL_COLOR: [f32; 4] = [0.0, 0.004, 0.012, 0.50];
pub(super) const MENU_COLOR: [f32; 4] = [0.0, 0.004, 0.012, 0.82];
const LEVEL_ZERO_SPACING_M: f64 = 78_271.5;
const DARK_DEPTH_M: f64 = -200.0;
const MENU_WIDTH: f64 = 420.0;
const SEARCH_WIDTH: f64 = 640.0;
const STATUS_INTERVAL_SECONDS: f64 = 0.1;
const LINE_HEIGHT: f64 = 1.35;
const STATUS_TEXT_SIZE: f64 = 16.0;
const FOOTER_ROWS: f64 = 7.0;
const CHARACTER_WIDTH: f64 = 0.41;
const MAP_MOUSE_HINT: &str =
    "Arrastar: mover o mapa   Roda e + -: zoom   Duplo clique: aproximar (direito: afastar)";
const MAP_KEYS_HINT: &str =
    "Ctrl + arrastar ou botão direito: girar e inclinar   Setas: mover (Shift: girar e inclinar)";

pub(super) type Line = (String, [f32; 4]);

pub struct Hud {
    pub labels: Vec<Label>,
    pub panels: Vec<Panel>,
}

impl Viewer {
    pub(super) fn hud(
        &mut self,
        cursor: Option<Geodetic>,
        pose: &Pose,
        system: &SolarSystem,
        (width, height): (f64, f64),
    ) -> Hud {
        let mut panels = Vec::new();
        let mut labels = self.name_labels(pose, (width, height), &mut panels);
        labels.extend(self.target_labels());
        let mut hud = Hud { labels, panels };
        if self.status_age >= STATUS_INTERVAL_SECONDS {
            let full = self.status_lines(cursor.as_ref(), pose, system);
            self.status = match self.shows_hints() {
                Some(true) => full,
                Some(false) => self.short_status(full, pose),
                None => Vec::new(),
            };
            self.status_age = 0.0;
        }
        let scale = self.text_scale;
        let margin = 14.0 * scale;
        let rows = self.status.len() as f64 + FOOTER_ROWS;
        let size = (STATUS_TEXT_SIZE * scale).min(height / (rows * LINE_HEIGHT));
        if !self.status.is_empty() {
            hud.block(&self.status, (margin, margin), size, PANEL_COLOR);
        }
        self.footer(&mut hud, (width, height));
        self.draw_settings(&mut hud, (width, height));
        self.draw_menu(&mut hud, (width, height));
        hud
    }

    fn status_lines(
        &self,
        cursor: Option<&Geodetic>,
        pose: &Pose,
        system: &SolarSystem,
    ) -> Vec<Line> {
        let focused = self.camera.body();
        let mut lines = if focused == Body::Earth {
            self.earth_lines(cursor, pose, system)
        } else {
            distant_body_lines(focused, system, pose)
        };
        lines.push(self.date_line());
        if focused == Body::Earth
            && let Some(sea) = self.sea_state()
        {
            lines.push((sea.line, TEXT_COLOR));
        }
        if focused == Body::Earth && self.cloud_detail().is_some() {
            let (latitude, longitude) = self.camera.focus();
            if let Some((text, is_warning)) =
                self.clouds.status(self.clock.now(), latitude, longitude)
            {
                let color = if is_warning {
                    WARNING_COLOR
                } else {
                    TEXT_COLOR
                };
                lines.push((text, color));
            }
        }
        if focused == Body::Earth && self.shows_snow {
            let (latitude, longitude) = self.camera.focus();
            let focus = Geodetic::new(latitude, longitude, 0.0);
            let snow = self
                .snow
                .status(self.clock.now(), focus, pose.geodetic, self.exaggeration);
            lines.extend(snow.into_iter().map(|(text, is_warning)| {
                let color = if is_warning {
                    WARNING_COLOR
                } else {
                    TEXT_COLOR
                };
                (text, color)
            }));
        }
        if matches!(focused, Body::Earth | Body::Moon) {
            let phase = phase_name(system.moon_phase());
            let lit = format::number(system.moon_illuminated_fraction() * 100.0, 0);
            lines.push((format!("Lua: {phase}, {lit}% iluminada"), TEXT_COLOR));
        }
        if pose.geodetic.height_m < DARK_DEPTH_M && focused == Body::Earth {
            let text = "Luz: da câmera, a luz do Sol não chega a esta profundidade";
            lines.push((text.to_owned(), WARNING_COLOR));
        } else if !self.uses_real_sun {
            let text = "Luz: artificial para ver o relevo, não é a luz real";
            lines.push((text.to_owned(), WARNING_COLOR));
        }
        if let Some(rate) = self.frames_per_second {
            lines.push((format!("FPS: {}", format::number(rate, 0)), MUTED_COLOR));
            lines.push((self.quality_text(), MUTED_COLOR));
        }
        if self.city_details.drawn().next().is_some() {
            let text = "Centro e praças: alturas, telhados, pontes, monumentos e equipamentos ilustrativos";
            lines.push((text.to_owned(), MUTED_COLOR));
            let text =
                "Ruas: fios ilustrativos; posição dos postes ajustada para a beira da calçada";
            lines.push((text.to_owned(), MUTED_COLOR));
        }
        if self.railways.drawn().next().is_some() {
            let text = "Ferrovias: plataformas sem mapa, coberturas, mastros, pilares e parte dos muros são ilustrativos";
            lines.push((text.to_owned(), MUTED_COLOR));
        }
        if self.airports.drawn().next().is_some() {
            let text = "Aeroporto: pintura e largura do táxi no padrão da aviação, não medidas";
            lines.push((text.to_owned(), MUTED_COLOR));
        }
        if self.vegetation.drawn().next().is_some() {
            let (latitude, longitude) = self.camera.focus();
            for metadata in self.vegetation.source().metadata() {
                if metadata.contains(latitude, longitude) {
                    let height = match metadata.height_origin {
                        HeightOrigin::Model => "altura da copa estimada por satélite".to_owned(),
                        HeightOrigin::Unknown => format!(
                            "sem altura na fonte, marcadas com {} m",
                            format::number(UNKNOWN_TREE_HEIGHT_M, 0)
                        ),
                    };
                    let text = format!(
                        "Árvores: posição gerada, {height}. Espécies e plantas pequenas ilustrativas"
                    );
                    lines.push((text, MUTED_COLOR));
                }
            }
        }
        let eye = pose.eye;
        if self.shows_streets
            && self
                .streets
                .drawn()
                .filter_map(|block| block.ribbons.as_ref())
                .any(|ribbons| ribbons.shows_marks_from(eye))
        {
            let text = "Marcas viárias: dados do OpenStreetMap, posição gerada ao longo da rua";
            lines.push((text.to_owned(), MUTED_COLOR));
        }
        if self.shows_streets {
            lines.extend(
                crate::streets::notes(self.streets.drawn(), eye)
                    .map(|text| (text.to_owned(), MUTED_COLOR)),
            );
        }
        if self.buildings.drawn().next().is_some() {
            lines.push((self.heights_text(), MUTED_COLOR));
            let (latitude, longitude) = self.camera.focus();
            if self
                .buildings
                .source()
                .lot_metadata()
                .any(|metadata| metadata.contains(latitude, longitude))
            {
                let text = "Muros, portões, quintais, escadas e terrenos baldios: ilustrativos; só os muros do OpenStreetMap têm posição real";
                lines.push((text.to_owned(), MUTED_COLOR));
            }
            if self.facade_detail().0 {
                let text = "Fachadas ilustrativas: a fachada real é desconhecida";
                lines.push((text.to_owned(), MUTED_COLOR));
                let text = "Luz à noite: cor, alcance dos postes e fachadas históricas iluminadas ilustrativos";
                lines.push((text.to_owned(), MUTED_COLOR));
            }
            let (latitude, longitude) = self.camera.focus();
            for metadata in self.buildings.source().color_metadata() {
                if metadata.area.contains(latitude, longitude) {
                    let period = &metadata.image_period;
                    let smallest = format::number(metadata.smallest_roof_m2, 0);
                    let text = format!(
                        "Telhados de {smallest} m² ou mais: cor de satélite ({period}), onde medida"
                    );
                    lines.push((text, MUTED_COLOR));
                }
            }
        }
        if focused == Body::Earth {
            lines.extend(self.known_issue_lines());
        }
        if let Some(problem) = self.first_problem() {
            lines.push((problem.clone(), WARNING_COLOR));
        }
        lines
    }

    pub(super) fn status_area(&self) -> Rect {
        let size = STATUS_TEXT_SIZE * self.text_scale;
        let longest = self
            .status
            .iter()
            .map(|(text, _)| text.chars().count())
            .max();
        Rect {
            left: 0.0,
            top: 0.0,
            right: (longest.unwrap_or(0) as f64 * CHARACTER_WIDTH + 2.0) * size,
            bottom: (self.status.len() as f64 * LINE_HEIGHT + 2.0) * size,
        }
    }

    fn first_problem(&self) -> Option<&String> {
        self.problem
            .as_ref()
            .or(self.buildings.problem())
            .or(self.city_details.problem())
            .or(self.airports.problem())
            .or(self.railways.problem())
            .or(self.known_places.problem.as_ref())
            .or(self.streets.problem())
            .or(self.world_roads.problem())
            .or(self.vegetation.problem())
            .or(self.world_names.problem.as_ref())
            .or(self.clouds.problem.as_ref())
            .or(self.snow.problem.as_ref())
    }

    pub(super) fn date_line(&self) -> Line {
        let civil = self.clock.now().civil();
        let date = format!(
            "{:02}/{:02}/{} {:02}:{:02} UTC",
            civil.day, civil.month, civil.year, civil.hour, civil.minute
        );
        if self.clock.is_live() {
            return (format!("Agora: {date}"), TEXT_COLOR);
        }
        let pace = if self.clock.is_paused() {
            "pausado".to_owned()
        } else {
            format!("{}×", format::number(self.clock.rate(), 0))
        };
        (
            format!("Simulado: {date}, {pace} (N volta para agora)"),
            WARNING_COLOR,
        )
    }

    fn earth_lines(
        &self,
        cursor: Option<&Geodetic>,
        pose: &Pose,
        system: &SolarSystem,
    ) -> Vec<Line> {
        let mode = self.camera.mode();
        let eye = pose.geodetic;
        let mut lines = vec![(
            format!("Earth, câmera: {} (C muda)", mode_name(mode)),
            TEXT_COLOR,
        )];
        if let Some(point) = cursor {
            let place = format::coordinates(point.latitude_deg, point.longitude_deg);
            lines.push((format!("Cursor: {place}"), TEXT_COLOR));
            lines.push((self.elevation_text(point), TEXT_COLOR));
        }
        lines.push((
            format!("Altitude da câmera: {}", format::distance(eye.height_m)),
            TEXT_COLOR,
        ));
        if self.turns_earth
            && mode == CameraMode::Orbit
            && stillness_among_stars(eye.height_m) > 0.5
        {
            let text = "Vista: parada entre as estrelas, a Terra gira";
            lines.push((text.to_owned(), MUTED_COLOR));
        }
        let surface = self.surface_below(eye.latitude_deg, eye.longitude_deg);
        if let Some(speed) = self.camera.walking_speed(surface) {
            let speed = format::number(speed * 3.6, 0);
            let hint = if mode == CameraMode::Free {
                ""
            } else {
                " (roda ajusta)"
            };
            lines.push((format!("Velocidade: {speed} km/h{hint}"), TEXT_COLOR));
        }
        if let Some(helicopter) = self.camera.helicopter() {
            let height = format::number(eye.height_m - surface, 0);
            let state = match (helicopter.is_moving, helicopter.is_touring()) {
                (false, _) => "parado, Espaço segue",
                (true, true) => "passeio automático",
                (true, false) => "voando, Espaço para",
            };
            lines.push((
                format!("Altura sobre o chão: {height} m ({state})"),
                TEXT_COLOR,
            ));
        }
        if self.exaggeration != 1.0 {
            let factor = format::number(self.exaggeration, 0);
            let text = format!("Altura aumentada {factor}×, não real (E muda)");
            lines.push((text, WARNING_COLOR));
        }
        lines.push(self.relief_status());
        let hour = system.local_solar_hour(self.camera.focus().1);
        lines.push((
            format!(
                "Hora solar local: {:02}:{:02}",
                hour as u32,
                (hour.fract() * 60.0) as u32
            ),
            TEXT_COLOR,
        ));
        let ocean = cursor
            .filter(|point| {
                self.elevation(point.latitude_deg, point.longitude_deg)
                    .is_some_and(|h| h < 0.0)
            })
            .map(|point| (point.latitude_deg, point.longitude_deg));
        if let Some((latitude, longitude)) = ocean {
            lines.push((self.tide_text(latitude, longitude, system), TEXT_COLOR));
        }
        lines
    }

    fn known_issue_lines(&self) -> Vec<Line> {
        let (latitude, longitude) = self.camera.focus();
        let here = Geodetic::new(latitude, longitude, 0.0).to_ecef();
        self.catalog
            .layers
            .iter()
            .flat_map(|layer| &layer.known_issues)
            .filter(|issue| {
                let there = Geodetic::new(issue.latitude, issue.longitude, 0.0).to_ecef();
                here.distance(there) < KNOWN_ISSUE_RADIUS_M
            })
            .map(|issue| {
                let obtained = format::number(issue.obtained_height_m, 0);
                let published = format::number(issue.published_height_m, 0);
                let text = format!(
                    "Falha da fonte: {} aparece com {obtained} m, o publicado é {published} m",
                    issue.place
                );
                (text, WARNING_COLOR)
            })
            .collect()
    }

    fn sea_state(&self) -> Option<SeaState> {
        let (latitude, longitude) = self.camera.focus();
        let eye = self.last_pose?.geodetic;
        (self.shows_sea && self.water.is_animated(eye))
            .then(|| self.water.sea_state(latitude, longitude))
            .flatten()
    }

    fn tide_text(&self, latitude: f64, longitude: f64, system: &SolarSystem) -> String {
        let instant = self.clock.now();
        let height = self.tides().height_m(latitude, longitude, instant);
        let trend = if self.tides().is_rising(latitude, longitude, instant) {
            "subindo"
        } else {
            "descendo"
        };
        let cycle = match TideCycle::at(system) {
            TideCycle::Spring => "sizígia",
            TideCycle::Neap => "quadratura",
            TideCycle::Intermediate => "entre sizígia e quadratura",
        };
        let sign = if height >= 0.0 { "+" } else { "" };
        let height = format::number(height, 2);
        let is_measured = self
            .tide_atlas
            .as_ref()
            .is_some_and(|atlas| atlas.place(latitude, longitude).is_some());
        let label = if is_measured {
            "Maré prevista"
        } else {
            "Maré astronômica teórica"
        };
        format!("{label}: {sign}{height} m do nível médio do mar, {trend}, {cycle}")
    }

    fn elevation_text(&self, point: &Geodetic) -> String {
        let Some((id, data)) = self.best_heights(point.latitude_deg, point.longitude_deg) else {
            return "Elevação: carregando".to_owned();
        };
        let Some(source_level) = data.source_level else {
            return "Elevação: sem dados neste ponto".to_owned();
        };
        let elevation = super::sample(id, &data.heights, point.latitude_deg, point.longitude_deg);
        let text = format::elevation(elevation);
        if source_level < self.finest_level(point.latitude_deg, point.longitude_deg) {
            format!("{text} (aproximada)")
        } else {
            text
        }
    }

    fn relief_status(&self) -> Line {
        if self.catalog.layers.is_empty() {
            let text = "Relevo ainda indisponível: exibindo elipsoide liso";
            return (text.to_owned(), WARNING_COLOR);
        }
        let (latitude, longitude) = self.camera.focus();
        let source = self
            .drawn_tile_at(latitude, longitude)
            .map(|(_, data)| data.source_level);
        match source {
            Some(Some(level)) => {
                let spacing = LEVEL_ZERO_SPACING_M / f64::from(1_u32 << level);
                let text = format!("Relevo: uma medida a cada {}", format::distance(spacing));
                (text, MUTED_COLOR)
            }
            Some(None) => (
                "Relevo: sem dados aqui, exibindo elipsoide liso".to_owned(),
                WARNING_COLOR,
            ),
            None => ("Relevo: carregando".to_owned(), MUTED_COLOR),
        }
    }

    fn target_labels(&self) -> Vec<Label> {
        self.targets
            .iter()
            .filter_map(|target| {
                let area = target.label?;
                Some(Label {
                    text: body_style::name(target.body).to_owned(),
                    position: (area.left as f32, area.top as f32),
                    size: (LABEL_SIZE * self.text_scale) as f32,
                    color: TEXT_COLOR,
                    anchor: Anchor::TopLeft,
                })
            })
            .collect()
    }

    fn footer(&self, hud: &mut Hud, (width, height): (f64, f64)) {
        let margin = 14.0 * self.text_scale;
        let (latitude, longitude) = self.camera.focus();
        let movement: &[&str] = match self.camera.mode() {
            _ if self.camera.body() != Body::Earth => {
                &["Arrastar: girar   Roda e + -: zoom   Setas: mover (Shift: girar e inclinar)"]
            }
            CameraMode::Orbit => &[MAP_MOUSE_HINT, MAP_KEYS_HINT],
            CameraMode::Free => &[
                MAP_MOUSE_HINT,
                MAP_KEYS_HINT,
                "Clique ou W A S D: o mouse vira a visão, Esc solta   W A S D: voar   R e F: subir e descer   Shift: rápido",
            ],
            CameraMode::Ground => {
                &["Mouse: olhar (Esc solta)   W A S D: andar   Shift: correr   Setas: virar"]
            }
            CameraMode::Helicopter => &[
                "A e D: virar   R e F: altura   Roda: velocidade   Espaço: parar ou seguir   Mouse: olhar (Esc solta)   Setas: virar",
            ],
        };
        let detailed = std::iter::once(
            "F9: configurações   Tab: menu   G: buscar lugar   C: câmera   P: pausar   , e .: ritmo   J e K: hora (Shift: dia)   N: agora   Backspace: reiniciar",
        )
        .chain(movement.iter().copied())
        .map(str::to_owned)
        .collect::<Vec<_>>();
        let hints = match self.shows_hints() {
            Some(true) => detailed,
            Some(false) => vec!["F9: configurações   Tab: menu".to_owned()],
            None => Vec::new(),
        };
        let longest = hints.iter().map(|hint| hint.chars().count()).max();
        let size = (13.0 * self.text_scale)
            .min(width / (longest.unwrap_or(1).max(1) as f64 * HINT_CHARACTER_WIDTH));
        let row_height = size * 1.5;
        let credits = if self.shows_credits {
            wrapped(&self.credits(latitude, longitude), CREDIT_COLUMNS)
        } else {
            Vec::new()
        };
        let mut place = |rows: Vec<String>, x: f64, anchor: Anchor| {
            let count = rows.len();
            for (row, text) in rows.into_iter().enumerate() {
                hud.labels.push(Label {
                    text,
                    position: (
                        x as f32,
                        (height - margin - (count - 1 - row) as f64 * row_height) as f32,
                    ),
                    size: size as f32,
                    color: MUTED_COLOR,
                    anchor,
                });
            }
        };
        place(credits, margin, Anchor::BottomLeft);
        place(hints, width - margin, Anchor::BottomRight);
        if let Some(notice) = &self.notice {
            hud.labels.push(Label {
                text: notice.clone(),
                position: ((width / 2.0) as f32, (height - margin * 6.0) as f32),
                size: (18.0 * self.text_scale) as f32,
                color: WARNING_COLOR,
                anchor: Anchor::BottomCenter,
            });
        }
    }

    fn credits(&self, latitude: f64, longitude: f64) -> String {
        let mut credits: Vec<String> = Vec::new();
        credits.extend(self.search.attribution().map(str::to_owned));
        for layer in self.catalog.layers_at(latitude, longitude) {
            credits.push(layer.attribution.to_string());
        }
        if self.camera.body() == Body::Earth {
            for attribution in self.water.atlas.credits(latitude, longitude) {
                credits.push(attribution.to_string());
            }
            if let Some(atlas) = self
                .tide_atlas
                .as_ref()
                .filter(|atlas| self.shows_sea && atlas.place(latitude, longitude).is_some())
            {
                credits.push(atlas.metadata().attribution.clone());
            }
            if let Some(sea) = self.sea_state() {
                credits.push(sea.attribution.to_string());
                credits.push(crate::layers::water::CREDIT.to_string());
            }
            credits.extend(
                self.loader
                    .ground_cover()
                    .credits(latitude, longitude)
                    .map(str::to_owned),
            );
            credits.extend(self.loader.world_color_credit().map(str::to_owned));
            credits.extend(
                self.loader
                    .ground_color()
                    .credits(latitude, longitude)
                    .map(str::to_owned),
            );
        }
        if self.buildings.drawn().next().is_some() {
            for metadata in self.buildings.source().metadata() {
                if metadata.contains(latitude, longitude) {
                    credits.push(metadata.attribution.to_string());
                }
            }
            for metadata in self.buildings.source().color_metadata() {
                if metadata.area.contains(latitude, longitude) {
                    credits.push(metadata.area.attribution.to_string());
                }
            }
            for metadata in self.buildings.source().lot_metadata() {
                if metadata.contains(latitude, longitude) {
                    credits.push(format!("Muros e quintais: {}", metadata.attribution));
                }
            }
        }
        if self.facade_detail().0 && self.buildings.drawn().next().is_some() {
            credits.push("Fachadas: interior adaptado de three.js (MIT)".to_owned());
            credits.push("Materiais das fachadas: ambientCG (CC0), PaintedPlaster017, Tiles132A, CorrugatedSteel005, Bricks059, Concrete034 e Wood049".to_owned());
            credits.push("Tipos de casa: desenhados a partir de fotos de D. M. de Andrade, LeRoc, chivunck, Paty Lavir e Rene Tigre (CC BY e CC BY-SA)".to_owned());
            credits.extend(
                self.buildings
                    .source()
                    .notes()
                    .attributions()
                    .map(str::to_owned),
            );
        }
        if self.remarkable.drawn().next().is_some() {
            credits.extend(self.remarkable.source().attributions().map(str::to_owned));
        }
        if self.city_details.drawn().next().is_some() {
            for metadata in self.city_details.source().metadata() {
                if metadata.contains(latitude, longitude) {
                    credits.push(metadata.attribution.to_string());
                }
            }
        }
        if self.vegetation.drawn().next().is_some() {
            credits.push(crate::layers::vegetation::CREDIT.to_owned());
            for metadata in self.vegetation.source().metadata() {
                if metadata.contains(latitude, longitude) {
                    credits.push(metadata.attribution.to_string());
                }
            }
        }
        if self.railways.drawn().next().is_some() {
            for metadata in self.railways.source().metadata() {
                if metadata.contains(latitude, longitude) {
                    credits.push(metadata.attribution.to_string());
                }
            }
        }
        if self.airports.drawn().next().is_some() {
            for metadata in self.airports.source().metadata() {
                if metadata.contains(latitude, longitude) {
                    credits.push(metadata.attribution.to_string());
                }
            }
        }
        if self.streets.drawn().next().is_some() {
            credits.push(crate::streets::CREDIT.to_owned());
            for metadata in self.streets.source().metadata() {
                if metadata.contains(latitude, longitude) {
                    credits.push(metadata.attribution.to_string());
                }
            }
        }
        if let Some(attribution) = self
            .world_roads
            .attribution()
            .filter(|_| self.shows_streets)
        {
            credits.push(attribution.to_owned());
        }
        if let Some(attribution) = self.world_names.attribution.as_ref().filter(|_| {
            self.settings.current.names != Names::Off && self.camera.body() == Body::Earth
        }) {
            credits.push(attribution.to_string());
        }
        if self.settings.current.names != Names::Off && self.camera.body() == Body::Earth {
            credits.extend(self.known_places.attributions().iter().cloned());
        }
        if self.settings.current.graphics.physical_sky {
            credits.push(crate::layers::sky::CREDIT.to_owned());
        }
        if let Some(stars) = &self.stars {
            credits.push(stars.metadata.attribution.clone());
        }
        if self.cloud_detail().is_some()
            && self.camera.body() == Body::Earth
            && let Some(attribution) = self.clouds.attribution(self.clock.now())
        {
            credits.push(attribution.to_owned());
            credits.push(crate::layers::clouds::CREDIT.to_owned());
        }
        if self.shows_snow && self.camera.body() == Body::Earth {
            let focus = Geodetic::new(latitude, longitude, 0.0);
            let eye = self.last_pose.map_or(focus, |pose| pose.geodetic);
            let snow = self
                .snow
                .attributions(self.clock.now(), focus, eye, self.exaggeration);
            credits.extend(snow.into_iter().map(str::to_owned));
        }
        credits.push(upscaling::CREDIT.to_owned());
        if self.settings.current.graphics.occlusion && self.camera.body() == Body::Earth {
            credits.push("Oclusão ambiente: XeGTAO, Intel (licença MIT)".to_owned());
        }
        if self.settings.current.graphics.shadows != Shadows::Off {
            credits.push(SHADOW_CREDIT.to_owned());
        }
        credits.push(crate::sound::CREDIT.to_owned());
        merged_credits(&credits)
    }

    fn draw_menu(&mut self, hud: &mut Hud, (width, height): (f64, f64)) {
        self.menu_areas.clear();
        let Some(menu) = &self.menu else {
            return;
        };
        let scale = self.text_scale;
        let items = menu.items(&self.menu_state());
        let lines = menu.header();
        let rows = (items.len() + lines.len()) as f64;
        let size = (18.0 * scale).min(height / (rows * 1.5 + 2.0));
        let row = size * 1.5;
        let panel_width = match menu.kind {
            MenuKind::Main => MENU_WIDTH,
            MenuKind::Places => SEARCH_WIDTH,
        } * scale;
        let left = (width - panel_width) / 2.0;
        let top = ((height - rows * row) / 2.0).max(0.0);
        let covered = Rect {
            left: left - size,
            top: top - size,
            right: left + panel_width,
            bottom: top + rows * row + size,
        };
        hud.labels.retain(|label| {
            let (x, y) = label.position;
            !covered.contains(f64::from(x), f64::from(y))
        });
        hud.panels.retain(|panel| {
            !covered.contains(
                f64::from(panel.area[0] as f32),
                f64::from(panel.area[1] as f32),
            )
        });
        hud.panels.push(Panel {
            area: [covered.left, covered.top, covered.right, covered.bottom],
            color: MENU_COLOR,
        });
        let mut text = |index: usize, text: String, color: [f32; 4]| {
            hud.labels.push(Label {
                text,
                position: (left as f32, (top + index as f64 * row) as f32),
                size: size as f32,
                color,
                anchor: Anchor::TopLeft,
            });
        };
        let header = lines.len();
        for (index, line) in lines.into_iter().enumerate() {
            text(index, line, MUTED_COLOR);
        }
        for (index, item) in items.into_iter().enumerate() {
            let (mark, color) = if index == menu.selected {
                ("> ", SELECTED_COLOR)
            } else {
                ("   ", TEXT_COLOR)
            };
            text(header + index, format!("{mark}{}", item.label), color);
            let line_top = top + (header + index) as f64 * row;
            self.menu_areas.push(Rect {
                left,
                top: line_top,
                right: left + panel_width,
                bottom: line_top + row,
            });
        }
    }
}

const KNOWN_ISSUE_RADIUS_M: f64 = 8_000.0;
const CREDIT_COLUMNS: usize = 120;
const HINT_CHARACTER_WIDTH: f64 = 0.46;
const SHADOW_CREDIT: &str = "Sombras: cascatas e filtro adaptados do Bevy (MIT ou Apache-2.0)";

impl Hud {
    fn block(&mut self, lines: &[Line], (left, top): (f64, f64), size: f64, color: [f32; 4]) {
        let row = size * LINE_HEIGHT;
        let longest = lines.iter().map(|(text, _)| text.chars().count()).max();
        let width = longest.unwrap_or(0) as f64 * size * CHARACTER_WIDTH;
        let padding = size * 0.5;
        self.panels.push(Panel {
            area: [
                left - padding,
                top - padding,
                left + width + padding,
                top + lines.len() as f64 * row + padding,
            ],
            color,
        });
        for (index, (text, color)) in lines.iter().enumerate() {
            self.labels.push(Label {
                text: text.clone(),
                position: (left as f32, (top + index as f64 * row) as f32),
                size: size as f32,
                color: *color,
                anchor: Anchor::TopLeft,
            });
        }
    }
}

fn merged_credits(credits: &[String]) -> String {
    let trimmed: Vec<&str> = credits
        .iter()
        .map(|text| text.trim_end_matches('.'))
        .collect();
    let mut kept: Vec<&str> = Vec::new();
    for (index, text) in trimmed.iter().enumerate() {
        let is_covered = trimmed.iter().enumerate().any(|(other, longer)| {
            other != index && longer.contains(text) && (longer.len() > text.len() || other < index)
        });
        if !is_covered {
            kept.push(text);
        }
    }
    kept.join("; ")
}

pub(super) fn wrapped(text: &str, columns: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let is_full = lines
            .last()
            .is_some_and(|line| line.chars().count() + word.chars().count() > columns);
        if is_full {
            lines.push(String::new());
        }
        if let Some(line) = lines.last_mut() {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn phase_name(phase: MoonPhase) -> &'static str {
    match phase {
        MoonPhase::New => "nova",
        MoonPhase::WaxingCrescent => "crescente",
        MoonPhase::FirstQuarter => "quarto crescente",
        MoonPhase::WaxingGibbous => "crescente gibosa",
        MoonPhase::Full => "cheia",
        MoonPhase::WaningGibbous => "minguante gibosa",
        MoonPhase::LastQuarter => "quarto minguante",
        MoonPhase::WaningCrescent => "minguante",
    }
}

fn distant_body_lines(body: Body, system: &SolarSystem, pose: &Pose) -> Vec<Line> {
    let radius = body.mean_radius_m();
    let position = system.position(body);
    let from_camera = position.distance(pose.eye) - radius;
    let kilometres = format::number(radius / 1000.0, 0);
    [
        body_style::name(body).to_owned(),
        format!("Raio: {kilometres} km"),
        format!("Distância da câmera: {}", format::distance(from_camera)),
        format!(
            "Distância da Terra: {}",
            format::distance(position.length())
        ),
    ]
    .map(|line| (line, TEXT_COLOR))
    .to_vec()
}
