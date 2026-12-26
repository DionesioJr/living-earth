use super::Viewer;
use super::hud::{Hud, MUTED_COLOR, PANEL_COLOR, SELECTED_COLOR, TEXT_COLOR};
use crate::format;
use crate::renderer::{Anchor, Label, Panel};

const SPEED_SIZE: f64 = 34.0;
const STREET_SIZE: f64 = 16.0;
const ABOVE_FOOTER: f64 = 84.0;
const CHARACTER: f64 = 0.55;
const WAITING: &str = "Procurando a rua mais próxima...";

impl Viewer {
    pub(super) fn draw_car_panel(&self, hud: &mut Hud, (width, height): (f64, f64)) {
        let Some(ride) = self.camera.ride() else {
            return;
        };
        if self.shows_hints().is_none() {
            return;
        }
        let (speed, street) = match ride.driving() {
            Some(driving) => (
                format!(
                    "{} km/h   {}",
                    format::number(driving.car.speed_km_h(), 0),
                    driving.car.gearbox.gear.label()
                ),
                self.garage
                    .street_name()
                    .unwrap_or("Fora da rua")
                    .to_owned(),
            ),
            None => (WAITING.to_owned(), String::new()),
        };
        let scale = self.text_scale;
        let large = if ride.driving().is_some() {
            SPEED_SIZE * scale
        } else {
            STREET_SIZE * scale
        };
        let small = STREET_SIZE * scale;
        let longest =
            (speed.chars().count() as f64 * large).max(street.chars().count() as f64 * small);
        let half = longest * CHARACTER / 2.0 + small;
        let bottom = height - ABOVE_FOOTER * scale;
        let top = bottom - large - small * 2.2;
        let middle = width - half - small;
        hud.panels.push(Panel {
            area: [middle - half, top, middle + half, bottom],
            color: PANEL_COLOR,
        });
        for (text, size, y, color) in [
            (speed, large, top + small * 0.4 + large, TEXT_COLOR),
            (street, small, bottom - small * 0.4, SELECTED_COLOR),
        ] {
            hud.labels.push(Label {
                text,
                position: (middle as f32, y as f32),
                size: size as f32,
                color: if ride.driving().is_some() {
                    color
                } else {
                    MUTED_COLOR
                },
                anchor: Anchor::BottomCenter,
            });
        }
    }
}
