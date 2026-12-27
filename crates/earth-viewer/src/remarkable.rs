use std::collections::HashSet;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use earth_core::buildings::BuildingStore;
use earth_core::city_details::CityDetailsStore;
use earth_core::data_file::DataError;
use earth_core::remarkable::{Reach, RemarkableMesh, RemarkableStore};
use earth_core::tile::TileId;

use crate::layers::remarkable::RemarkableBlock;
use crate::renderer::Gpu;
use crate::tile_stream::TileSource;

const REACHES_M: [f64; 3] = [700.0, 2_500.0, 30_000.0];
const DETAILS: [Reach; 3] = [Reach::Near, Reach::Middle, Reach::Far];

pub struct CityBuildings {
    pub store: BuildingStore,
    pub replaced: Arc<HashSet<String>>,
    pub details: CityDetailsStore,
}

impl Deref for CityBuildings {
    type Target = BuildingStore;

    fn deref(&self) -> &BuildingStore {
        &self.store
    }
}

pub fn regions_folder(regions: &Path) -> PathBuf {
    std::env::var_os("EARTH_REMARKABLE_BUILDINGS").map_or_else(
        || regions.to_path_buf(),
        |data| PathBuf::from(data).join("regions"),
    )
}

impl TileSource for RemarkableStore {
    type Block = RemarkableBlock;

    fn reaches_m(&self) -> &'static [f64] {
        &REACHES_M
    }

    fn covers(&self, tile: TileId) -> bool {
        self.covers(tile)
    }

    fn bytes(block: &RemarkableBlock) -> u64 {
        block.bytes()
    }

    fn load(
        &self,
        tile: TileId,
        detail: usize,
        gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<RemarkableBlock>, DataError> {
        let mesh = RemarkableMesh::build(tile, &self.in_tile(tile), DETAILS[detail], ground_m);
        Ok(RemarkableBlock::upload(gpu, &mesh))
    }
}
