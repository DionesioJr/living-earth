use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;

use super::{Building, FacadeStyle, StyleBook, SurfaceColor};
use crate::data_file::{DataError, read_optional, region_folders};

const DATASET: &str = "buildings_of_note";
const FILE_NAME: &str = "notes.json";

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RoofKind {
    #[default]
    Flat,
    Gable,
    Hip,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DomeShape {
    Round,
    Pointed,
    Bell,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Dome {
    pub shape: DomeShape,
    pub color: SurfaceColor,
    pub drum: SurfaceColor,
    pub radius_m: f64,
    #[serde(default)]
    pub finial_m: f64,
    #[serde(default)]
    pub is_open: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pediment {
    pub toward: f64,
    pub width_m: f64,
    pub rise_m: f64,
    #[serde(default)]
    pub is_curved: bool,
    #[serde(default)]
    pub finial_m: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Clock {
    pub toward: f64,
    pub height_m: f64,
    pub radius_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tower {
    pub toward: f64,
    pub offset_m: f64,
    pub width_m: f64,
    pub height_m: f64,
    pub style: u16,
    pub dome: Dome,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Front {
    pub toward: f64,
    pub spread: f64,
    pub style: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Design {
    pub style: u16,
    pub fronts: Vec<Front>,
    pub height_m: Option<f64>,
    pub from_m: Option<f64>,
    pub roof: Option<SurfaceColor>,
    pub roof_kind: RoofKind,
    pub dome: Option<Dome>,
    pub pediments: Vec<Pediment>,
    pub clocks: Vec<Clock>,
    pub towers: Vec<Tower>,
    pub has_merlons: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrontEntry {
    toward: f64,
    spread: f64,
    style: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TowerEntry {
    toward: f64,
    #[serde(default)]
    offset_m: f64,
    width_m: f64,
    height_m: f64,
    style: String,
    dome: Dome,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    style: Option<String>,
    #[serde(default)]
    is_modern: bool,
    #[serde(default)]
    fronts: Vec<FrontEntry>,
    height_m: Option<f64>,
    from_m: Option<f64>,
    roof: Option<SurfaceColor>,
    #[serde(default)]
    roof_kind: RoofKind,
    dome: Option<Dome>,
    #[serde(default)]
    pediments: Vec<Pediment>,
    #[serde(default)]
    clocks: Vec<Clock>,
    #[serde(default)]
    towers: Vec<TowerEntry>,
    #[serde(default)]
    has_merlons: bool,
}

#[derive(Deserialize)]
struct NotesFile {
    attribution: String,
    styles: BTreeMap<String, FacadeStyle>,
    buildings: HashMap<String, Entry>,
}

#[derive(Debug, Default)]
pub struct Notes {
    pub(super) styles: StyleBook,
    designs: HashMap<String, Option<Arc<Design>>>,
    attributions: Vec<String>,
}

impl Notes {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        let mut notes = Self::default();
        for folder in region_folders(regions, DATASET)? {
            let path = folder.join(FILE_NAME);
            if let Some(bytes) = read_optional(&path)? {
                notes
                    .add(&bytes)
                    .map_err(|detail| DataError::InvalidContent { path, detail })?;
            }
        }
        Ok(notes)
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), String> {
        let file: NotesFile = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
        let mut names = HashMap::new();
        for (name, style) in file.styles {
            if let Some(problem) = style.problem() {
                return Err(format!("estilo {name}: {problem}"));
            }
            let index = self
                .styles
                .push(style)
                .ok_or_else(|| "estilos demais".to_owned())?;
            names.insert(name, index);
        }
        let index = |name: &str| {
            names
                .get(name)
                .copied()
                .ok_or_else(|| format!("estilo desconhecido: {name}"))
        };
        for (id, entry) in file.buildings {
            let Some(style) = &entry.style else {
                if !entry.is_modern {
                    return Err(format!("{id}: falta o estilo ou a marca de moderno"));
                }
                self.designs.insert(id, None);
                continue;
            };
            let fronts = entry
                .fronts
                .iter()
                .map(|front| {
                    Ok(Front {
                        toward: front.toward,
                        spread: front.spread,
                        style: index(&front.style)?,
                    })
                })
                .collect::<Result<_, String>>()?;
            let towers = entry
                .towers
                .iter()
                .map(|tower| {
                    Ok(Tower {
                        toward: tower.toward,
                        offset_m: tower.offset_m,
                        width_m: tower.width_m,
                        height_m: tower.height_m,
                        style: index(&tower.style)?,
                        dome: tower.dome,
                    })
                })
                .collect::<Result<_, String>>()?;
            let design = Design {
                style: index(style)?,
                fronts,
                height_m: entry.height_m,
                from_m: entry.from_m,
                roof: entry.roof,
                roof_kind: entry.roof_kind,
                dome: entry.dome,
                pediments: entry.pediments,
                clocks: entry.clocks,
                towers,
                has_merlons: entry.has_merlons,
            };
            self.designs.insert(id, Some(Arc::new(design)));
        }
        self.attributions.push(file.attribution);
        Ok(())
    }

    pub fn attributions(&self) -> impl Iterator<Item = &str> {
        self.attributions.iter().map(String::as_str)
    }

    pub(super) fn apply(&self, buildings: &mut [Building]) {
        if self.designs.is_empty() {
            return;
        }
        for building in buildings {
            let Some(design) = self.designs.get(&building.id) else {
                continue;
            };
            let Some(design) = design else {
                building.is_historic = false;
                continue;
            };
            let style = self.styles.get(design.style);
            building.estimated_height_m = None;
            building.source_height_m = design.height_m.or(building.source_height_m);
            building.facade = Some(style.wall);
            building.roof = design.roof.or(building.roof);
            building.is_historic = true;
            building.design = Some(design.clone());
        }
    }
}

#[cfg(test)]
mod tests;
