use bytemuck::{Pod, Zeroable};
use serde::Deserialize;

use std::sync::Arc;

use super::{HouseBook, SurfaceColor};

pub const MOST_STYLES: usize = 128;
pub const MOST_STYLE_FLOORS: usize = 10;
const GENERIC_FLOORS: u16 = 10;
const TALLEST_ORNATE_FLOORS: u16 = 6;
const GENERIC_STOREY_M: f64 = 4.5;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Opening {
    #[default]
    None,
    Rect,
    Arch,
    Segment,
    Ribbon,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    #[default]
    Glass,
    Shutter,
    Door,
    Grille,
    Void,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Balcony {
    #[default]
    None,
    Each,
    Continuous,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WindowCrown {
    #[default]
    None,
    Triangle,
    Arc,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Floor {
    pub height_m: f64,
    pub opening: Opening,
    pub fill: Fill,
    pub width_m: f64,
    pub sill_m: f64,
    pub top_m: f64,
    pub balcony: Balcony,
    pub crown: WindowCrown,
    pub centre_width_m: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FacadeStyle {
    pub wall: SurfaceColor,
    pub trim: SurfaceColor,
    pub frame: SurfaceColor,
    pub plinth: SurfaceColor,
    pub rail: SurfaceColor,
    pub bay_m: f64,
    #[serde(default)]
    pub parapet_m: f64,
    #[serde(default)]
    pub plinth_m: f64,
    #[serde(default)]
    pub pilasters: bool,
    #[serde(default)]
    pub rustication: bool,
    #[serde(default)]
    pub balustrade: bool,
    #[serde(default)]
    pub cornices: bool,
    #[serde(default)]
    pub varies_paint: bool,
    pub floors: Vec<Floor>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct StyleRecord {
    wall: [f32; 4],
    trim: [f32; 4],
    frame: [f32; 4],
    plinth: [f32; 4],
    rail: [f32; 4],
    shape: [f32; 4],
    floors: [[[f32; 4]; 2]; MOST_STYLE_FLOORS],
}

#[derive(Clone, Debug)]
pub struct StyleBook {
    styles: Vec<FacadeStyle>,
    records: Vec<StyleRecord>,
    houses: Arc<HouseBook>,
}

impl FacadeStyle {
    pub fn nominal_height_m(&self) -> f64 {
        self.floors.iter().map(|floor| floor.height_m).sum()
    }

    pub fn stretch(&self, height_m: f64) -> f64 {
        (height_m - self.parapet_m).max(1.0) / self.nominal_height_m().max(1.0)
    }

    pub fn bays(&self, length_m: f64) -> (u32, f64) {
        let count = (length_m / self.bay_m + 0.5).floor().max(1.0);
        (count as u32, length_m / count)
    }

    pub fn problem(&self) -> Option<&'static str> {
        if self.floors.is_empty() || self.floors.len() > MOST_STYLE_FLOORS {
            return Some("a fachada precisa de 1 a 10 andares");
        }
        (self.bay_m <= 0.5 || self.floors.iter().any(|floor| floor.height_m <= 0.0))
            .then_some("vão ou altura de andar inválidos")
    }

    fn record(&self) -> StyleRecord {
        let color = |SurfaceColor(channels): SurfaceColor, extra: f64| {
            let [red, green, blue] = channels.map(linear);
            [red, green, blue, extra as f32]
        };
        let flags = u32::from(self.pilasters)
            | u32::from(self.rustication) << 1
            | u32::from(self.balustrade) << 2
            | u32::from(self.varies_paint) << 3
            | u32::from(self.cornices) << 4;
        let mut floors = [[[0.0; 4]; 2]; MOST_STYLE_FLOORS];
        let mut bottom = 0.0;
        for (slot, floor) in floors.iter_mut().zip(&self.floors) {
            let kind = floor.opening as u32 + 10 * floor.fill as u32;
            let dressing = floor.balcony as u32 + 10 * floor.crown as u32;
            *slot = [
                [bottom, floor.height_m, floor.width_m, floor.sill_m].map(|value| value as f32),
                [
                    floor.top_m as f32,
                    kind as f32,
                    dressing as f32,
                    floor.centre_width_m as f32,
                ],
            ];
            bottom += floor.height_m;
        }
        StyleRecord {
            wall: color(self.wall, self.floors.len() as f64),
            trim: color(self.trim, self.nominal_height_m()),
            frame: color(self.frame, 0.0),
            plinth: color(self.plinth, 0.0),
            rail: color(self.rail, 0.0),
            shape: [
                self.bay_m as f32,
                self.parapet_m as f32,
                self.plinth_m as f32,
                flags as f32,
            ],
            floors,
        }
    }
}

fn linear(channel: u8) -> f32 {
    let value = f32::from(channel) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn old_floor(height_m: f64, opening: Opening, fill: Fill, sill_m: f64, top_m: f64) -> Floor {
    Floor {
        height_m,
        opening,
        fill,
        width_m: 1.2,
        sill_m,
        top_m,
        ..Floor::default()
    }
}

fn old_style(bay_m: f64, floors: Vec<Floor>) -> FacadeStyle {
    FacadeStyle {
        wall: SurfaceColor([214, 190, 140]),
        trim: SurfaceColor([236, 230, 214]),
        frame: SurfaceColor([96, 52, 40]),
        plinth: SurfaceColor([120, 112, 104]),
        rail: SurfaceColor([40, 40, 44]),
        bay_m,
        parapet_m: 0.8,
        plinth_m: 0.6,
        pilasters: false,
        rustication: false,
        balustrade: false,
        cornices: true,
        varies_paint: true,
        floors,
    }
}

fn generic_styles() -> Vec<FacadeStyle> {
    let mut styles = Vec::new();
    for floors in 1..=GENERIC_FLOORS {
        for variant in 0..2 {
            let is_plain = floors > TALLEST_ORNATE_FLOORS;
            let upper_shape = if is_plain {
                Opening::Rect
            } else if variant == 0 {
                Opening::Arch
            } else {
                Opening::Segment
            };
            let mut list = vec![old_floor(
                4.8,
                Opening::Arch,
                Fill::Door,
                0.05,
                if floors == 1 { 3.4 } else { 3.9 },
            )];
            for level in 1..floors {
                let mut floor = old_floor(4.4, upper_shape, Fill::Glass, 0.35, 3.4);
                if level == 1 && !is_plain {
                    floor.balcony = if variant == 0 {
                        Balcony::Each
                    } else {
                        Balcony::Continuous
                    };
                    floor.sill_m = 0.05;
                }
                list.push(floor);
            }
            styles.push(old_style(2.2, list));
        }
    }
    let mut hall = old_style(
        4.0,
        vec![Floor {
            width_m: 2.2,
            ..old_floor(6.0, Opening::Arch, Fill::Door, 0.05, 4.4)
        }],
    );
    hall.wall = SurfaceColor([206, 200, 184]);
    hall.varies_paint = false;
    styles.push(hall);
    styles
}

impl Default for StyleBook {
    fn default() -> Self {
        let styles = generic_styles();
        let records = styles.iter().map(FacadeStyle::record).collect();
        Self {
            styles,
            records,
            houses: Arc::default(),
        }
    }
}

impl StyleBook {
    pub fn generic(height_m: f64, seed: u32) -> u16 {
        let floors = ((height_m - 0.8) / GENERIC_STOREY_M).round().max(1.0) as u16;
        (floors.min(GENERIC_FLOORS) - 1) * 2 + (seed & 1) as u16
    }

    pub fn warehouse() -> u16 {
        GENERIC_FLOORS * 2
    }

    pub fn push(&mut self, style: FacadeStyle) -> Option<u16> {
        if self.styles.len() >= MOST_STYLES {
            return None;
        }
        self.records.push(style.record());
        self.styles.push(style);
        Some((self.styles.len() - 1) as u16)
    }

    pub fn get(&self, index: u16) -> &FacadeStyle {
        &self.styles[usize::from(index).min(self.styles.len() - 1)]
    }

    pub fn houses(&self) -> &HouseBook {
        &self.houses
    }

    pub fn records(&self) -> &[StyleRecord] {
        &self.records
    }
}
