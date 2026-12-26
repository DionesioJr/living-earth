use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use earth_core::buildings::BuildingStore;
use earth_core::city_details::CityDetailsStore;
use earth_core::data_file::DataError;
use earth_core::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M};
use earth_core::ground_color::{CLASS_TILE_PIXELS, COLOR_TILE_PIXELS, ColorTile, GroundColorStore};
use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;
use earth_core::vector_tiles::StreetStore;
use earth_core::vegetation::{
    Ground, Habitat, HabitatSources, ObservedGround, PlantLibrary, PlantModels, Tree,
    VegetationStore,
};
use earth_core::water_layer::WaterAtlas;

use super::carpet::{CARPET_LEVELS_BELOW, carpet};
use super::meadow::{Built, MeadowFolders, PlantChunk};
use super::scatter::{Site, chunk_variants, scatter};
use super::{MANIFEST, MODELS};
use crate::vegetation::EVERY_TREE;

const AREA_LEVEL: u8 = 14;
const CANOPY_CELLS: usize = 512;
const GRID_CELLS: f64 = 256.0;
const WET_INLAND: u8 = 90;
const SEA: u8 = 96;
const HIGH_TIDE_M: f64 = 1.1;
const KEPT_AREAS: usize = 12;
const LAWN_LIFT_M: f64 = 0.38;
const LAWN_COLOR: [f32; 3] = [0.085, 0.165, 0.035];
const UNKNOWN_COLOR: [f32; 3] = [0.07, 0.11, 0.035];

pub(super) struct Sources {
    terrain: Arc<TerrainStore>,
    colors: Arc<GroundColorStore>,
    details: CityDetailsStore,
    streets: StreetStore,
    buildings: BuildingStore,
    water: Arc<WaterAtlas>,
    vegetation: VegetationStore,
    variants: Vec<usize>,
    kinds: Vec<PlantModels>,
    areas: Mutex<VecDeque<(TileId, Arc<Area>)>>,
}

struct Area {
    habitat: Habitat,
    canopy: Vec<bool>,
    color: Option<ColorTile>,
    ground: TileId,
    heights: Arc<earth_core::terrain::Heightfield>,
}

fn canopy_of(tile: TileId, trees: &[Tree]) -> Vec<bool> {
    let cells = CANOPY_CELLS as f64;
    let width_m = tile.bounds().size.to_radians()
        * SEMI_MAJOR_AXIS_M
        * tile.bounds().latitude(0.5).to_radians().cos();
    let mut canopy = vec![false; CANOPY_CELLS * CANOPY_CELLS];
    for tree in trees {
        let (column, row) = (
            tree.column / GRID_CELLS * cells,
            tree.row / GRID_CELLS * cells,
        );
        let radius = tree.crown_radius_m / width_m * cells;
        let span = |middle: f64| {
            (middle - radius).max(0.0) as usize
                ..((middle + radius + 1.0).max(0.0) as usize).min(CANOPY_CELLS)
        };
        for y in span(row) {
            for x in span(column) {
                if (x as f64 + 0.5 - column).hypot(y as f64 + 0.5 - row) <= radius {
                    canopy[y * CANOPY_CELLS + x] = true;
                }
            }
        }
    }
    canopy
}

fn linear(byte: u8) -> f32 {
    let value = f32::from(byte) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn pixel(column: f64, row: f64, side: usize) -> usize {
    let index = |fraction: f64| ((fraction * side as f64).max(0.0) as usize).min(side - 1);
    index(row) * side + index(column)
}

fn dominant(weights: &[u8]) -> ObservedGround {
    let marked: u32 = weights.iter().map(|weight| u32::from(*weight)).sum();
    let asphalt = 255_u32.saturating_sub(marked);
    let kinds = [
        ObservedGround::Grass,
        ObservedGround::Soil,
        ObservedGround::Concrete,
        ObservedGround::Sand,
    ];
    kinds
        .into_iter()
        .zip(weights)
        .map(|(kind, weight)| (u32::from(*weight), kind))
        .fold((asphalt, ObservedGround::Asphalt), |best, found| {
            if found.0 > best.0 { found } else { best }
        })
        .1
}

fn observed(color: &ColorTile, column: f64, row: f64) -> Option<ObservedGround> {
    let weights = color.class_weights.as_ref()?;
    let at = pixel(column, row, CLASS_TILE_PIXELS) * 4;
    Some(dominant(&weights[at..at + 4]))
}

impl Sources {
    fn area(&self, tile: TileId) -> Result<Arc<Area>, DataError> {
        let kept = self.areas.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, area)) = kept.iter().find(|(id, _)| *id == tile) {
            return Ok(area.clone());
        }
        drop(kept);
        let area = Arc::new(self.build_area(tile)?);
        let mut kept = self.areas.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push_back((tile, area.clone()));
        while kept.len() > KEPT_AREAS {
            kept.pop_front();
        }
        Ok(area)
    }

    fn build_area(&self, tile: TileId) -> Result<Area, DataError> {
        let color = self.colors.tile(tile)?;
        let vegetation = self.vegetation.load(tile)?;
        let painted = self.water.paint(tile);
        if let Some(problem) = painted.problem {
            return Err(problem);
        }
        let water = painted.image;
        let details = if self.details.covers(tile) {
            self.details.load(tile)?
        } else {
            Default::default()
        };
        let buildings: Vec<_> = if self.buildings.covers(tile) {
            let found = self.buildings.load(tile)?.buildings;
            found.into_iter().map(|building| building.rings).collect()
        } else {
            Vec::new()
        };
        let streets = self.streets.load(tile)?.streets;
        let bounds = tile.bounds();
        let (latitude, longitude) = (bounds.latitude(0.5), bounds.longitude(0.5));
        let finest = self
            .terrain
            .catalog()
            .finest_level(latitude, longitude)
            .unwrap_or(0);
        let ground = TileId::containing(finest.min(AREA_LEVEL), latitude, longitude);
        let heights = self.terrain.load(ground).heightfield;
        let habitat = Habitat::build(
            tile,
            &HabitatSources {
                observed: &|latitude, longitude| {
                    let (column, row) = bounds.fractions(latitude, longitude);
                    observed(color.as_ref()?, column, row)
                },
                vegetation: &|latitude, longitude| {
                    let (column, row) = bounds.fractions(latitude, longitude);
                    vegetation
                        .as_ref()
                        .map_or(0, |grid| grid.kind_at(column, row))
                },
                is_water: &|latitude, longitude| {
                    let (column, row) = bounds.fractions(latitude, longitude);
                    let at = pixel(column, row, water.size) * 2;
                    water.mips[0][at] > WET_INLAND || water.mips[0][at + 1] > SEA
                },
                is_flooded_at_high_tide: &|latitude, longitude| {
                    let (column, row) = ground.bounds().fractions(latitude, longitude);
                    heights.sample(column, row) < HIGH_TIDE_M
                },
                details: &details,
                streets: &streets,
                buildings: &buildings,
            },
        );
        let canopy = vegetation.map_or_else(Vec::new, |grid| {
            canopy_of(tile, &grid.plant(tile, EVERY_TREE))
        });
        Ok(Area {
            habitat,
            canopy,
            color,
            ground,
            heights,
        })
    }

    fn on_site<Made>(
        &self,
        tile: TileId,
        make: impl FnOnce(&Site, TileId) -> Made,
    ) -> Result<Made, DataError> {
        let below = tile.level - AREA_LEVEL;
        let anchor = TileId::new(AREA_LEVEL, tile.x >> below, tile.y >> below);
        let area = self.area(anchor)?;
        let bounds = anchor.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let site = Site {
            tile,
            frame: &frame,
            ground: &|latitude, longitude| {
                let (column, row) = bounds.fractions(latitude, longitude);
                area.habitat.at(column, row)
            },
            is_under_tree: &|latitude, longitude| {
                let (column, row) = bounds.fractions(latitude, longitude);
                area.canopy
                    .get(pixel(column, row, CANOPY_CELLS))
                    .is_some_and(|covered| *covered)
            },
            height_m: &|latitude, longitude| {
                let (column, row) = bounds.fractions(latitude, longitude);
                let lift = if area.habitat.at(column, row) == Ground::Lawn {
                    LAWN_LIFT_M
                } else {
                    0.0
                };
                let (column, row) = area.ground.bounds().fractions(latitude, longitude);
                area.heights.sample(column, row) + lift
            },
            color: &|latitude, longitude, ground| {
                if ground == Ground::Lawn {
                    return LAWN_COLOR;
                }
                let (column, row) = bounds.fractions(latitude, longitude);
                area.color.as_ref().map_or(UNKNOWN_COLOR, |color| {
                    let at = pixel(column, row, COLOR_TILE_PIXELS / 2) * 4;
                    let found = &color.mips[1][at..at + 3];
                    [linear(found[0]), linear(found[1]), linear(found[2])]
                })
            },
            variants: &self.variants,
        };
        Ok(make(&site, anchor))
    }

    pub(super) fn build(&self, tile: TileId) -> Result<Built, DataError> {
        if tile.level == AREA_LEVEL + CARPET_LEVELS_BELOW {
            let found = self.on_site(tile, |site, anchor| carpet(site, anchor, &self.kinds))?;
            return Ok(Built::Carpet(found.map(Arc::new)));
        }
        let found = self.on_site(tile, |site, anchor| {
            scatter(site).map(|chunk| Arc::new(PlantChunk { anchor, chunk }))
        })?;
        Ok(Built::Chunk(found))
    }

    pub(super) fn open(
        folders: &MeadowFolders,
        terrain: Arc<TerrainStore>,
        colors: Arc<GroundColorStore>,
        water: Arc<WaterAtlas>,
    ) -> Result<Self, DataError> {
        let library = PlantLibrary::parse(MANIFEST, MODELS).expect("embedded plant models");
        let counts: Vec<usize> = library
            .kinds
            .iter()
            .map(|kind| kind.variants.len())
            .collect();
        Ok(Self {
            terrain,
            colors,
            details: CityDetailsStore::open(&folders.details)?,
            streets: StreetStore::open(&folders.regions)?,
            buildings: BuildingStore::open(&folders.regions)?,
            water,
            vegetation: VegetationStore::open(&folders.regions)?,
            variants: chunk_variants(&counts),
            kinds: library.kinds,
            areas: Mutex::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mixed_pixel_takes_its_largest_class_not_asphalt() {
        assert_eq!(dominant(&[110, 90, 30, 0]), ObservedGround::Grass);
        assert_eq!(dominant(&[40, 120, 0, 0]), ObservedGround::Soil);
        assert_eq!(dominant(&[20, 10, 0, 0]), ObservedGround::Asphalt);
    }
}
