use earth_core::airports::{AirportMesh, AirportStore};
use earth_core::data_file::DataError;
use earth_core::tile::TileId;

use crate::layers::airports::AirportPavement;
use crate::renderer::Gpu;
use crate::tile_stream::TileSource;

const REACHES_M: [f64; 2] = [6_000.0, 20_000.0];

impl TileSource for AirportStore {
    type Block = AirportPavement;

    fn reaches_m(&self) -> &'static [f64] {
        &REACHES_M
    }

    fn covers(&self, tile: TileId) -> bool {
        self.covers(tile)
    }

    fn bytes(block: &AirportPavement) -> u64 {
        block.bytes()
    }

    fn load(
        &self,
        tile: TileId,
        detail: usize,
        gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<AirportPavement>, DataError> {
        let content = self.load(tile)?;
        let mesh = AirportMesh::build(tile, &content.areas, detail == 0, ground_m);
        Ok(AirportPavement::upload(gpu, &mesh))
    }
}
