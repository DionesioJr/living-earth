use std::path::{Path, PathBuf};

use earth_core::city_details::{CityDetailsStore, DetailMesh};
use earth_core::data_file::DataError;
use earth_core::tile::TileId;

use crate::layers::city_details::CityDetailsBlock;
use crate::renderer::Gpu;
use crate::tile_stream::TileSource;

const REACHES_M: [f64; 1] = [3_500.0];

pub fn regions_folder(regions: &Path) -> PathBuf {
    std::env::var_os("EARTH_CITY_DETAILS").map_or_else(
        || regions.to_path_buf(),
        |data| PathBuf::from(data).join("regions"),
    )
}

impl TileSource for CityDetailsStore {
    type Block = CityDetailsBlock;

    fn reaches_m(&self) -> &'static [f64] {
        &REACHES_M
    }

    fn covers(&self, tile: TileId) -> bool {
        self.covers(tile)
    }

    fn bytes(block: &CityDetailsBlock) -> u64 {
        block.bytes()
    }

    fn load(
        &self,
        tile: TileId,
        _detail: usize,
        gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<CityDetailsBlock>, DataError> {
        let content = self.load(tile)?;
        let mesh = DetailMesh::build(tile, &content, ground_m);
        Ok(CityDetailsBlock::upload(gpu, mesh))
    }
}
