use earth_core::data_file::DataError;
use earth_core::tile::TileId;
use earth_core::vegetation::{TreeBlock, VegetationDetail, VegetationStore};

use crate::layers::vegetation::TreeCluster;
use crate::renderer::Gpu;
use crate::tile_stream::TileSource;

const REACHES_M: [f64; 3] = [1_200.0, 3_500.0, 9_000.0];
const DETAILS: [VegetationDetail; 3] = [
    VegetationDetail {
        spacing_cells: 2.0,
        smallest_crown_m: 0.0,
    },
    VegetationDetail {
        spacing_cells: 3.2,
        smallest_crown_m: 0.0,
    },
    VegetationDetail {
        spacing_cells: 6.5,
        smallest_crown_m: 5.0,
    },
];

impl TileSource for VegetationStore {
    type Block = TreeCluster;

    fn reaches_m(&self) -> &'static [f64] {
        &REACHES_M
    }

    fn covers(&self, tile: TileId) -> bool {
        self.covers(tile)
    }

    fn bytes(cluster: &TreeCluster) -> u64 {
        cluster.bytes()
    }

    fn load(
        &self,
        tile: TileId,
        detail: usize,
        gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<TreeCluster>, DataError> {
        let Some(grid) = self.load(tile)? else {
            return Ok(None);
        };
        let trees = grid.plant(tile, DETAILS[detail]);
        let block = TreeBlock::build(tile, &trees, ground_m);
        Ok(TreeCluster::upload(gpu, &block, detail))
    }
}
