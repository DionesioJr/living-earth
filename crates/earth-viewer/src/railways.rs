use std::path::{Path, PathBuf};

use earth_core::data_file::DataError;
use earth_core::railways::{RailwayDetail, RailwayMesh, RailwayStore};
use earth_core::tile::TileId;

use crate::layers::railways::RailwayBlock;
use crate::renderer::Gpu;
use crate::tile_stream::TileSource;

pub struct RailwayQuality {
    pub level: RailwayDetail,
    pub distance: f64,
    pub fade_m: [f32; 2],
}

pub const QUALITY: RailwayQuality = RailwayQuality {
    level: RailwayDetail::Near,
    distance: 1.0,
    fade_m: [380.0, 500.0],
};

const REACHES_M: [f64; 2] = [1_400.0, 7_000.0];

pub fn regions_folder(regions: &Path) -> PathBuf {
    std::env::var_os("EARTH_RAILWAYS").map_or_else(
        || regions.to_path_buf(),
        |data| PathBuf::from(data).join("regions"),
    )
}

impl TileSource for RailwayStore {
    type Block = RailwayBlock;

    fn reaches_m(&self) -> &'static [f64] {
        &REACHES_M
    }

    fn covers(&self, tile: TileId) -> bool {
        self.covers(tile)
    }

    fn bytes(block: &RailwayBlock) -> u64 {
        block.bytes()
    }

    fn load(
        &self,
        tile: TileId,
        detail: usize,
        gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<RailwayBlock>, DataError> {
        let content = self.load(tile)?;
        let level = if detail == 0 {
            QUALITY.level
        } else {
            RailwayDetail::Far
        };
        let mesh = RailwayMesh::build(tile, &content, level, ground_m);
        Ok(RailwayBlock::upload(gpu, mesh))
    }
}
