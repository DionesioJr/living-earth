use earth_core::buildings::{BuildingDetail, BuildingMesh, BuildingStore};
use earth_core::data_file::DataError;
use earth_core::tile::TileId;

use crate::layers::buildings::BuildingBlock;
use crate::renderer::Gpu;
use crate::tile_stream::TileSource;

const REACHES_M: [f64; 4] = [2_500.0, 5_000.0, 9_000.0, 20_000.0];
const DETAILS: [BuildingDetail; 4] = [
    BuildingDetail::FULL,
    BuildingDetail {
        smallest_box_m: 0.0,
        smallest_outline_m: 20.0,
    },
    BuildingDetail {
        smallest_box_m: 8.0,
        smallest_outline_m: 40.0,
    },
    BuildingDetail {
        smallest_box_m: 15.0,
        smallest_outline_m: 60.0,
    },
];

impl TileSource for BuildingStore {
    type Block = BuildingBlock;

    fn reaches_m(&self) -> &'static [f64] {
        &REACHES_M
    }

    fn covers(&self, tile: TileId) -> bool {
        self.covers(tile)
    }

    fn bytes(block: &BuildingBlock) -> u64 {
        block.bytes()
    }

    fn load(
        &self,
        tile: TileId,
        detail: usize,
        gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<BuildingBlock>, DataError> {
        let content = self.load(tile)?;
        let mesh = BuildingMesh::build(tile, &content.buildings, DETAILS[detail], ground_m);
        Ok(BuildingBlock::upload(gpu, &mesh))
    }
}
