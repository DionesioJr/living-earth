use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use earth_core::buildings::{BuildingStore, Heritage, Notes};
use earth_core::city_details::CityDetailsStore;
use earth_core::collision::{Sheet, Shown, World};
use earth_core::data_file::DataError;
use earth_core::railways::RailwayStore;
use earth_core::remarkable::RemarkableStore;
use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;
use earth_core::vector_tiles::StreetStore;
use earth_core::vegetation::{TreeBlock, VegetationDetail, VegetationStore};
use glam::DVec3;

use crate::buildings::{data_folder, lots_folder, notes_folder, raised_ground};
use crate::railways;
use crate::remarkable::regions_folder;
use crate::renderer::Gpu;
use crate::streets;
use crate::tile_stream::{TileSource, TileStream};

const REACHES_M: [f64; 1] = [900.0];
const EVERY_TREE: VegetationDetail = VegetationDetail {
    block_cells: 1,
    widening: 1.0,
    narrowest_crown_m: 4.0,
    widest_crown_m: 16.0,
};

pub struct SolidSource {
    buildings: BuildingStore,
    details: CityDetailsStore,
    trees: VegetationStore,
    remarkable: RemarkableStore,
    railways: RailwayStore,
    streets: StreetStore,
    replaced: Arc<HashSet<String>>,
}

impl SolidSource {
    pub fn open(regions: &Path, details_folder: &Path) -> Result<Self, DataError> {
        let remarkable = RemarkableStore::open(&regions_folder(regions))?;
        let railways = RailwayStore::open(&railways::regions_folder(regions))?;
        Ok(Self {
            buildings: BuildingStore::open_split(regions, &data_folder(regions))?
                .with_lots(&lots_folder(regions))?
                .with_heritage(Heritage::open(details_folder)?)
                .with_notes(Notes::open(&notes_folder(regions))?),
            details: CityDetailsStore::open(details_folder)?,
            trees: VegetationStore::open(regions)?,
            replaced: railways.replaced_with(&remarkable.replaced()),
            remarkable,
            railways,
            streets: StreetStore::open(&streets::regions_folder(regions))?,
        })
    }

    pub fn sheet(
        &self,
        tile: TileId,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Sheet, DataError> {
        let mut sheet = Sheet::new(tile);
        if self.buildings.covers(tile) {
            let mut buildings = self.buildings.load(tile)?.buildings;
            buildings.retain(|building| !self.replaced.contains(&building.id));
            let raised = raised_ground(&self.details, tile)?;
            let floor_m = |latitude: f64, longitude: f64| {
                let terrain_m = ground_m(latitude, longitude);
                raised.as_ref().map_or(terrain_m, |raised| {
                    raised.height_m(latitude, longitude, terrain_m)
                })
            };
            sheet.add_buildings(tile, &buildings, self.buildings.style_book(), floor_m);
        }
        sheet.add_remarkable(tile, &self.remarkable.in_tile(tile), ground_m);
        if self.details.covers(tile) {
            let details = self.details.load(tile)?;
            sheet.add_details(tile, &details, ground_m);
            sheet.add_floors(tile, &details, ground_m);
        }
        if self.streets.covers(tile) {
            sheet.add_streets(tile, &self.streets.load(tile)?.streets, ground_m);
        }
        if self.railways.covers(tile) {
            sheet.add_railways(tile, &self.railways.load(tile)?, ground_m);
        }
        if self.trees.covers(tile)
            && let Some(grid) = self.trees.load(tile)?
        {
            let trees = grid.plant(tile, EVERY_TREE);
            sheet.add_trunks(&TreeBlock::build(tile, &trees, ground_m));
        }
        Ok(sheet)
    }
}

impl TileSource for SolidSource {
    type Block = Arc<Sheet>;

    fn reaches_m(&self) -> &'static [f64] {
        &REACHES_M
    }

    fn covers(&self, tile: TileId) -> bool {
        self.buildings.covers(tile)
            || self.details.covers(tile)
            || self.railways.covers(tile)
            || self.streets.covers(tile)
            || self.trees.covers(tile)
            || self.remarkable.covers(tile)
    }

    fn bytes(sheet: &Arc<Sheet>) -> u64 {
        sheet.bytes()
    }

    fn load(
        &self,
        tile: TileId,
        _detail: usize,
        _gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<Arc<Sheet>>, DataError> {
        let sheet = self.sheet(tile, ground_m)?;
        Ok((!sheet.is_empty()).then(|| Arc::new(sheet)))
    }
}

pub struct Solids {
    stream: TileStream<SolidSource>,
}

impl Solids {
    pub fn start(source: SolidSource, terrain: Arc<TerrainStore>) -> Self {
        Self {
            stream: TileStream::start(source, terrain),
        }
    }

    pub fn update(&mut self, gpu: &Gpu, eye: DVec3, is_on_earth: bool) {
        self.stream
            .update(gpu, eye, &[DVec3::ZERO; 5], 1.0, 0, is_on_earth);
    }

    pub fn world(&self, focus: (f64, f64), shown: Shown, exaggeration: f64) -> World {
        let sheets = self.stream.drawn().cloned();
        World::new(focus.0, focus.1, sheets, shown, exaggeration)
    }

    pub fn pending(&self) -> usize {
        self.stream.pending()
    }
}
