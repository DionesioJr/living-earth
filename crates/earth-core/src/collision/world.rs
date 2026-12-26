use std::sync::Arc;

use glam::{DVec2, DVec3};

use super::sheet::{CELL_M, Layer, Sheet, Triangle};
use crate::geodesy::{EnuFrame, Geodetic};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub buildings: bool,
    pub details: bool,
    pub trees: bool,
}

pub(super) type Visit<'a> = dyn FnMut(&Triangle, [DVec3; 3], &Sheet, DVec2) + 'a;

pub struct World {
    frame: EnuFrame,
    sheets: Vec<(Arc<Sheet>, DVec2)>,
    shown: Shown,
    pub(super) exaggeration: f64,
    top: f64,
}

impl Shown {
    pub const ALL: Self = Self {
        buildings: true,
        details: true,
        trees: true,
    };

    fn includes(self, layer: Layer) -> bool {
        match layer {
            Layer::Building => self.buildings,
            Layer::Detail => self.details,
            Layer::Tree => self.trees,
        }
    }
}

impl World {
    pub fn new(
        latitude: f64,
        longitude: f64,
        sheets: impl IntoIterator<Item = Arc<Sheet>>,
        shown: Shown,
        exaggeration: f64,
    ) -> Self {
        let frame = Geodetic::new(latitude, longitude, 0.0).enu_frame();
        let mut top = f64::NEG_INFINITY;
        let sheets = sheets
            .into_iter()
            .filter(|sheet| !sheet.is_empty())
            .map(|sheet| {
                top = top.max(sheet.top_above + sheet.top_ground * exaggeration);
                let offset = sheet.frame.from_ecef(frame.origin).truncate();
                (sheet, offset)
            })
            .collect();
        Self {
            frame,
            sheets,
            shown,
            exaggeration,
            top,
        }
    }

    pub(super) fn sheets(&self) -> impl Iterator<Item = &(Arc<Sheet>, DVec2)> {
        self.sheets.iter().filter(|_| self.shown.details)
    }

    pub fn is_empty(&self) -> bool {
        self.sheets.is_empty()
    }

    pub fn local(&self, latitude: f64, longitude: f64, height: f64) -> DVec3 {
        let on_ground = Geodetic::new(latitude, longitude, 0.0).to_ecef();
        self.frame.from_ecef(on_ground).truncate().extend(height)
    }

    pub fn geographic(&self, at: DVec2) -> (f64, f64) {
        let flat = Geodetic::from_ecef(self.frame.to_ecef(at.extend(0.0)));
        (flat.latitude_deg, flat.longitude_deg)
    }

    pub fn top(&self) -> f64 {
        self.top
    }

    pub(super) fn around(&self, at: DVec2, reach: f64, visit: &mut Visit) {
        for (sheet, offset) in &self.sheets {
            let centre = at + *offset;
            let cell = |value: f64| (value / CELL_M).floor() as i32;
            for column in cell(centre.x - reach)..=cell(centre.x + reach) {
                for row in cell(centre.y - reach)..=cell(centre.y + reach) {
                    for index in sheet.cell((column, row)) {
                        let triangle = &sheet.triangles[*index as usize];
                        if !self.shown.includes(triangle.layer) {
                            continue;
                        }
                        let mut corners = triangle.solid(self.exaggeration);
                        for corner in &mut corners {
                            corner.x -= offset.x;
                            corner.y -= offset.y;
                        }
                        visit(triangle, corners, sheet, *offset);
                    }
                }
            }
        }
    }
}
