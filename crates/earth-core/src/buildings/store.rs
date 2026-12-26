use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;

use super::lots::LotLayers;
use super::{Design, Heritage, Lot, Notes, StyleRecord};
use crate::data_file::{DataError, open_layers, region_folders};
use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, encoding_problem, read_tile};

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Building {
    pub id: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub floors: Option<u32>,
    #[serde(rename = "height")]
    pub source_height_m: Option<f64>,
    #[serde(rename = "min_height")]
    pub clearance_m: Option<f64>,
    pub rings: Vec<Vec<LongitudeLatitude>>,
    #[serde(default, rename = "estimated_height")]
    pub estimated_height_m: Option<f64>,
    #[serde(default)]
    pub front: Option<u16>,
    #[serde(default)]
    pub joined: u8,
    #[serde(default)]
    pub main_street: bool,
    #[serde(default)]
    pub crowding: u8,
    #[serde(default)]
    pub block: Option<u32>,
    #[serde(default)]
    pub old_town: bool,
    #[serde(skip)]
    pub roof: Option<SurfaceColor>,
    #[serde(skip)]
    pub facade: Option<SurfaceColor>,
    #[serde(skip)]
    pub is_historic: bool,
    #[serde(skip)]
    pub design: Option<Arc<Design>>,
    #[serde(skip)]
    pub lots: Vec<Lot>,
}

impl Building {
    pub fn height_m(&self) -> Option<f64> {
        self.source_height_m.or(self.estimated_height_m)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(try_from = "String")]
pub struct SurfaceColor(pub [u8; 3]);

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct BuildingTile {
    pub buildings: Vec<Building>,
}

#[derive(Debug, Deserialize)]
struct BuildingColor {
    id: String,
    roof: Option<SurfaceColor>,
    facade: Option<SurfaceColor>,
}

#[derive(Debug, Default, Deserialize)]
struct ColorTile {
    buildings: Vec<BuildingColor>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ColorMetadata {
    #[serde(flatten)]
    pub area: BuildingMetadata,
    pub image_period: String,
    pub smallest_roof_m2: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BuildingMetadata {
    pub attribution: String,
    #[serde(default)]
    pub estimated_heights: Option<serde_json::Value>,
    pub level: u8,
    pub encoding: String,
    pub bounds: [f64; 4],
}

pub struct BuildingStore {
    layers: Vec<(PathBuf, BuildingMetadata)>,
    colors: Vec<(PathBuf, ColorMetadata)>,
    heritage: Heritage,
    notes: Notes,
    lots: LotLayers,
}

impl TryFrom<String> for SurfaceColor {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let value = text
            .strip_prefix('#')
            .filter(|digits| {
                digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
            })
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
            .ok_or_else(|| format!("cor inválida: {text}"))?;
        let [_, red, green, blue] = value.to_be_bytes();
        Ok(Self([red, green, blue]))
    }
}

impl BuildingMetadata {
    pub fn contains(&self, latitude: f64, longitude: f64) -> bool {
        let [west, south, east, north] = self.bounds;
        (west..=east).contains(&longitude) && (south..=north).contains(&latitude)
    }

    fn touches(&self, tile: TileId) -> bool {
        let [west, south, east, north] = self.bounds;
        let area = tile.bounds();
        tile.level == self.level
            && west < area.east()
            && area.west < east
            && south < area.north
            && area.south() < north
    }
}

impl BuildingStore {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        Self::open_split(regions, regions)
    }

    pub fn open_split(regions: &Path, buildings: &Path) -> Result<Self, DataError> {
        Ok(Self {
            layers: open_layers(
                region_folders(buildings, "buildings")?,
                |metadata: &BuildingMetadata| encoding_problem(&metadata.encoding),
            )?,
            colors: open_layers(
                region_folders(regions, "building_colors")?,
                |metadata: &ColorMetadata| encoding_problem(&metadata.area.encoding),
            )?,
            heritage: Heritage::default(),
            notes: Notes::default(),
            lots: LotLayers::open(regions)?,
        })
    }

    pub fn with_lots(mut self, regions: &Path) -> Result<Self, DataError> {
        self.lots = LotLayers::open(regions)?;
        Ok(self)
    }

    pub fn lot_metadata(&self) -> impl Iterator<Item = &BuildingMetadata> {
        self.lots.attributions()
    }

    pub fn with_heritage(mut self, heritage: Heritage) -> Self {
        self.heritage = heritage;
        self
    }

    pub fn with_notes(mut self, notes: Notes) -> Self {
        self.notes = notes;
        self
    }

    pub fn notes(&self) -> &Notes {
        &self.notes
    }

    pub fn styles(&self) -> &[StyleRecord] {
        self.notes.styles.records()
    }

    pub fn style_book(&self) -> &super::StyleBook {
        &self.notes.styles
    }

    pub fn metadata(&self) -> impl Iterator<Item = &BuildingMetadata> {
        self.layers.iter().map(|(_, metadata)| metadata)
    }

    pub fn color_metadata(&self) -> impl Iterator<Item = &ColorMetadata> {
        self.colors.iter().map(|(_, metadata)| metadata)
    }

    pub fn covers(&self, tile: TileId) -> bool {
        self.metadata().any(|metadata| metadata.touches(tile))
    }

    pub fn load(&self, tile: TileId) -> Result<BuildingTile, DataError> {
        let mut merged = BuildingTile::default();
        for (folder, metadata) in &self.layers {
            if metadata.touches(tile)
                && let Some(mut found) = read_tile::<BuildingTile>(folder, tile)?
            {
                self.lots.attach(folder, tile, &mut found.buildings)?;
                merged.buildings.extend(found.buildings);
            }
        }
        self.paint(tile, &mut merged.buildings)?;
        self.heritage.apply(&mut merged.buildings);
        for building in &mut merged.buildings {
            if building.is_historic {
                building.estimated_height_m = None;
            }
        }
        self.notes.apply(&mut merged.buildings);
        Ok(merged)
    }

    fn paint(&self, tile: TileId, buildings: &mut [Building]) -> Result<(), DataError> {
        let mut found = HashMap::new();
        for (folder, metadata) in &self.colors {
            if metadata.area.touches(tile)
                && let Some(colors) = read_tile::<ColorTile>(folder, tile)?
            {
                found.extend(
                    colors
                        .buildings
                        .into_iter()
                        .map(|color| (color.id.clone(), color)),
                );
            }
        }
        for building in buildings {
            if let Some(color) = found.get(&building.id) {
                building.roof = color.roof;
                building.facade = color.facade;
            }
        }
        Ok(())
    }
}
