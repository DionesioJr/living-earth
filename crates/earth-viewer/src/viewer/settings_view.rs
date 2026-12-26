use earth_core::solar::Body;

use super::hud::{
    Hud, Line as StatusLine, MENU_COLOR, MUTED_COLOR, PANEL_COLOR, SELECTED_COLOR, TEXT_COLOR,
    WARNING_COLOR, wrapped,
};
use super::settings::Button;
use super::{Rect, Viewer};
use crate::camera::{CameraMode, Pose};
use crate::format;
use crate::menu::mode_name;
use crate::renderer::{Anchor, Label, Panel};
use crate::settings::{Choice, Overlay, Profile};
use crate::settings_panel::{Hit, LINES, Line, profile_explanation};

const BUTTON_TEXT: &str = "Configurações (F9)";
const WALK_TEXT: &str = "Caminhar (Enter)";
const DRIVE_TEXT: &str = "Dirigir (F10)";
const LEAVE_CAR_TEXT: &str = "Sair do carro (F10)";
const FLY_TEXT: &str = "Voltar a voar (Enter)";
const SUGGESTION_TEXT: &str = "O mapa está muito lento neste computador.";
const OPEN_TEXT: &str = "[Ver configurações]";
const DISMISS_TEXT: &str = "[Não mostrar de novo]";
const CHARACTER: f64 = 0.52;
const ROW: f64 = 1.5;
const PANEL_WIDTH: f64 = 46.0;
const TALLEST_PANEL: f64 = 26.0;
const VALUE_COLUMN: f64 = 20.0;
const NEXT_COLUMN: f64 = 34.0;
const WEIGHT_COLUMN: f64 = 38.0;
const EXPLANATION_ROWS: usize = 3;
const BUTTON_COLOR: [f32; 4] = [0.02, 0.07, 0.16, 0.85];
const HIGHLIGHT_COLOR: [f32; 4] = [0.05, 0.17, 0.36, 0.90];

fn label(text: impl Into<String>, (x, y): (f64, f64), size: f64, color: [f32; 4]) -> Label {
    Label {
        text: text.into(),
        position: (x as f32, y as f32),
        size: size as f32,
        color,
        anchor: Anchor::TopLeft,
    }
}

fn text_width(text: &str, size: f64) -> f64 {
    text.chars().count() as f64 * size * CHARACTER
}

fn area(left: f64, top: f64, width: f64, height: f64) -> Rect {
    Rect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

fn filled(rect: Rect, color: [f32; 4]) -> Panel {
    Panel {
        area: [rect.left, rect.top, rect.right, rect.bottom],
        color,
    }
}

impl Viewer {
    pub(super) fn short_status(&self, full: Vec<StatusLine>, pose: &Pose) -> Vec<StatusLine> {
        let height = format::distance(pose.geodetic.height_m);
        let camera = mode_name(self.camera.mode());
        let mut lines = vec![
            (format!("Câmera: {camera}, {height}"), TEXT_COLOR),
            self.date_line(),
        ];
        if let Some(rate) = self.frames_per_second {
            lines.push((format!("FPS: {}", format::number(rate, 0)), MUTED_COLOR));
        }
        lines.extend(
            full.into_iter()
                .filter(|(text, color)| *color == WARNING_COLOR && !text.starts_with("Simulado")),
        );
        lines
    }

    pub(super) fn quality_text(&self) -> String {
        let reach = format::number(self.quality.reach() * 100.0, 0);
        let profile = self.settings.current.profile_name();
        let minimum = if self.settings.current.graphics.automatic {
            format!(" (mínimo {} FPS)", self.settings.current.target_rate)
        } else {
            String::new()
        };
        let scale = format::number(self.quality.render_scale() * 100.0, 0);
        format!("Perfil: {profile}{minimum}, alcance {reach}%, resolução {scale}%")
    }

    pub(super) fn buttons_area(&self, width: f64) -> Rect {
        let button = self.button_area(width);
        let size = 14.0 * self.text_scale;
        Rect {
            left: button.right
                - text_width(FLY_TEXT, size)
                - text_width(LEAVE_CAR_TEXT, size)
                - size * 2.4,
            bottom: button.bottom + size * 2.4,
            ..button
        }
    }

    fn button_area(&self, width: f64) -> Rect {
        let size = 14.0 * self.text_scale;
        let wide = text_width(BUTTON_TEXT, size) + size;
        let margin = 14.0 * self.ui.dpi_scale;
        area(width - margin - wide, margin, wide, size * 2.0)
    }

    pub(super) fn draw_settings(&mut self, hud: &mut Hud, (width, height): (f64, f64)) {
        self.ui.buttons.clear();
        self.ui.hits.clear();
        if self.menu.is_some() {
            return;
        }
        if self.ui.panel.is_some() {
            self.draw_panel(hud, (width, height));
            return;
        }
        let size = 14.0 * self.text_scale;
        let button = self.button_area(width);
        hud.panels.push(filled(button, BUTTON_COLOR));
        hud.labels.push(label(
            BUTTON_TEXT,
            (button.left + size / 2.0, button.top + size * 0.4),
            size,
            TEXT_COLOR,
        ));
        self.ui.buttons.push((button, Button::OpenSettings));
        self.draw_walk_button(hud, button, size);
        if self.ui.suggests_lighter() {
            self.draw_suggestion(hud, (width, height));
        }
    }

    fn draw_walk_button(&mut self, hud: &mut Hud, above: Rect, size: f64) {
        if self.camera.body() != Body::Earth {
            return;
        }
        let text = if self.camera.mode() == CameraMode::Ground {
            FLY_TEXT
        } else {
            WALK_TEXT
        };
        let wide = text_width(text, size) + size;
        let top = above.top + size * 2.4;
        let button = area(above.right - wide, top, wide, size * 2.0);
        hud.panels.push(filled(button, BUTTON_COLOR));
        let at = (button.left + size / 2.0, button.top + size * 0.4);
        hud.labels.push(label(text, at, size, TEXT_COLOR));
        self.ui.buttons.push((button, Button::Walk));
        self.draw_drive_button(hud, button, size);
    }

    fn draw_drive_button(&mut self, hud: &mut Hud, beside: Rect, size: f64) {
        let text = if self.camera.mode() == CameraMode::Car {
            LEAVE_CAR_TEXT
        } else {
            DRIVE_TEXT
        };
        let wide = text_width(text, size) + size;
        let left = beside.left - size * 0.4 - wide;
        let button = area(left, beside.top, wide, size * 2.0);
        hud.panels.push(filled(button, BUTTON_COLOR));
        let at = (button.left + size / 2.0, button.top + size * 0.4);
        hud.labels.push(label(text, at, size, TEXT_COLOR));
        self.ui.buttons.push((button, Button::Drive));
    }

    fn draw_suggestion(&mut self, hud: &mut Hud, (width, height): (f64, f64)) {
        let parts = [SUGGESTION_TEXT, OPEN_TEXT, DISMISS_TEXT];
        let whole: String = parts.concat();
        let size = (14.0 * self.text_scale).min(width / (text_width(&whole, 1.0) + 8.0));
        let total = text_width(&whole, size) + 4.0 * size;
        let top = height - 150.0 * self.text_scale;
        let mut left = (width - total) / 2.0;
        hud.panels.push(filled(
            area(left - size, top - size * 0.4, total + size, size * 2.0),
            PANEL_COLOR,
        ));
        for (index, part) in parts.into_iter().enumerate() {
            let color = if index == 0 {
                MUTED_COLOR
            } else {
                SELECTED_COLOR
            };
            hud.labels.push(label(part, (left, top), size, color));
            let wide = text_width(part, size);
            let button = [Button::OpenSettings, Button::DismissSuggestion];
            if index > 0 {
                let clickable = area(left, top - size * 0.4, wide, size * 2.0);
                self.ui.buttons.push((clickable, button[index - 1]));
            }
            left += wide + 2.0 * size;
        }
    }

    fn panel_header(&self) -> Vec<StatusLine> {
        let rate = self.frames_per_second.map_or_else(
            || "ainda sem medida".to_owned(),
            |rate| format::number(rate, 0),
        );
        let still = if self.is_idle() && self.frames_per_second.is_some() {
            " (imagem parada: última medida)"
        } else {
            ""
        };
        let profile = self.settings.current.profile_name();
        let mut lines = vec![
            ("Configurações".to_owned(), SELECTED_COLOR),
            (
                format!("FPS agora: {rate}{still}   Perfil em uso: {profile}"),
                TEXT_COLOR,
            ),
        ];
        if let Some(warning) = &self.settings.warning {
            lines.push((warning.clone(), WARNING_COLOR));
        }
        lines
    }

    fn draw_panel(&mut self, hud: &mut Hud, (width, height): (f64, f64)) {
        let size = (16.0 * self.text_scale)
            .min(height / TALLEST_PANEL)
            .min(width / (PANEL_WIDTH + 3.0));
        let row = size * ROW;
        let wide = PANEL_WIDTH * size;
        let header = self.panel_header();
        let fixed = header.len() + EXPLANATION_ROWS + 1;
        let lines = LINES.len();
        let room = ((height / row) as usize).saturating_sub(fixed + 2);
        let shown = room.clamp(3, lines);
        let Some(panel) = &mut self.ui.panel else {
            return;
        };
        panel.show(shown);
        let (selected, first) = (panel.selected, panel.first_shown);
        let tall = (fixed + shown) as f64 * row + size;
        let left = (width - wide) / 2.0;
        let top = ((height - tall) / 2.0).max(0.0);
        let frame = area(left - size, top, wide + 2.0 * size, tall);
        hud.labels.clear();
        hud.panels.clear();
        hud.panels.push(filled(frame, MENU_COLOR));
        hud.panels.push(filled(frame, MENU_COLOR));
        let mut y = top + size * 0.5;
        for (text, color) in header {
            hud.labels.push(label(text, (left, y), size, color));
            y += row;
        }
        let list_top = y;
        for (index, line) in LINES.iter().enumerate().skip(first).take(shown) {
            self.draw_line(hud, (index, *line), index == selected, (left, y), size);
            y += row;
        }
        let edge = left + wide - size;
        if first > 0 {
            hud.labels
                .push(label("▲", (edge, list_top), size, MUTED_COLOR));
        }
        if first + shown < lines {
            hud.labels
                .push(label("▼", (edge, y - row), size, MUTED_COLOR));
        }
        let explanation = match LINES[selected] {
            Line::Option(setting) => {
                format!("{} Peso: {}.", setting.explanation(), setting.weight())
            }
            Line::Restore => "Volta todas as opções ao padrão: perfil Qualidade.".to_owned(),
            Line::Close => "Fecha este painel. As escolhas já estão salvas.".to_owned(),
            _ => profile_explanation(self.settings.current.profile()).to_owned(),
        };
        let columns = (PANEL_WIDTH / CHARACTER) as usize - 4;
        for (index, text) in wrapped(&explanation, columns)
            .into_iter()
            .take(EXPLANATION_ROWS)
            .enumerate()
        {
            let below = y + index as f64 * row + size * 0.3;
            hud.labels
                .push(label(text, (left, below), size, MUTED_COLOR));
        }
        let hint = "Setas: escolher e mudar   Enter ou clique: próximo valor   Esc: fechar";
        hud.labels.push(label(
            hint,
            (left, y + EXPLANATION_ROWS as f64 * row + size * 0.3),
            size * 0.85,
            MUTED_COLOR,
        ));
        self.ui.hits.push((frame, Hit::Frame));
    }

    fn draw_line(
        &mut self,
        hud: &mut Hud,
        (index, line): (usize, Line),
        is_selected: bool,
        (left, y): (f64, f64),
        size: f64,
    ) {
        let whole = area(
            left,
            y - size * 0.2,
            PANEL_WIDTH * size - 1.5 * size,
            size * ROW,
        );
        let color = if is_selected {
            SELECTED_COLOR
        } else {
            TEXT_COLOR
        };
        if is_selected && line != Line::Profiles {
            hud.panels.push(filled(whole, HIGHLIGHT_COLOR));
        }
        let indented = (left + size, y);
        match line {
            Line::Heading(title) => {
                hud.labels.push(label(title, (left, y), size, MUTED_COLOR));
                return;
            }
            Line::Profiles => {
                self.draw_profiles(hud, is_selected, indented, size);
                return;
            }
            Line::Restore => {
                hud.labels
                    .push(label("Restaurar o padrão", indented, size, color));
            }
            Line::Close => hud.labels.push(label("Fechar", indented, size, color)),
            Line::Option(setting) => {
                hud.labels
                    .push(label(setting.title(), indented, size, color));
                let value_left = left + VALUE_COLUMN * size;
                let next_left = left + NEXT_COLUMN * size;
                hud.labels.push(label("‹", (value_left, y), size, color));
                hud.labels.push(label(
                    setting.value(&self.settings.current),
                    (value_left + 1.5 * size, y),
                    size,
                    color,
                ));
                hud.labels.push(label("›", (next_left, y), size, color));
                hud.labels.push(label(
                    setting.weight(),
                    (left + WEIGHT_COLUMN * size, y),
                    size * 0.85,
                    MUTED_COLOR,
                ));
                for (x, step) in [(value_left, -1), (next_left, 1)] {
                    let arrow = area(x - size * 0.6, whole.top, size * 1.8, size * ROW);
                    self.ui.hits.push((arrow, Hit::Step(index, step)));
                }
            }
        }
        self.ui.hits.push((whole, Hit::Line(index)));
    }

    fn draw_profiles(
        &mut self,
        hud: &mut Hud,
        is_selected: bool,
        (mut left, y): (f64, f64),
        size: f64,
    ) {
        let in_use = self.settings.current.profile();
        for (profile, _, name) in Profile::ALL {
            let wide = text_width(name, size) + size;
            let button = area(left, y - size * 0.2, wide, size * ROW);
            let is_current = in_use == Some(*profile);
            let background = if is_current {
                HIGHLIGHT_COLOR
            } else {
                BUTTON_COLOR
            };
            hud.panels.push(filled(button, background));
            let color = match (is_current, is_selected) {
                (true, _) => SELECTED_COLOR,
                (false, true) => TEXT_COLOR,
                (false, false) => MUTED_COLOR,
            };
            hud.labels
                .push(label(*name, (left + size / 2.0, y), size, color));
            self.ui.hits.push((button, Hit::Profile(*profile)));
            left += wide + size * 0.4;
        }
    }

    pub(super) fn shows_hints(&self) -> Option<bool> {
        match self.settings.current.overlay {
            Overlay::Complete => Some(true),
            Overlay::Short => Some(false),
            Overlay::Hidden => None,
        }
    }
}
