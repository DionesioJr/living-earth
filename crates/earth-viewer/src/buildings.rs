use std::path::{Path, PathBuf};
use std::sync::Arc;

use earth_core::buildings::{BuildingDetail, BuildingMesh, WallSet};
use earth_core::city_details::{CityDetailsStore, RaisedGround};
use earth_core::data_file::DataError;
use earth_core::tile::TileId;

use crate::layers::buildings::BuildingBlock;
use crate::remarkable::CityBuildings;
use crate::renderer::Gpu;
use crate::tile_stream::TileSource;

const DETAILS_WITH_WALLS: usize = 2;
const REACHES_M: [f64; 5] = [600.0, 2_500.0, 5_000.0, 9_000.0, 20_000.0];
const DETAILS: [BuildingDetail; 5] = [
    BuildingDetail::FULL,
    BuildingDetail {
        has_yards: false,
        has_far_walls: true,
        ..BuildingDetail::FULL
    },
    BuildingDetail {
        smallest_box_m: 0.0,
        smallest_outline_m: 20.0,
        has_ornaments: false,
        has_yards: false,
        has_far_walls: false,
        is_solid: false,
    },
    BuildingDetail {
        smallest_box_m: 8.0,
        smallest_outline_m: 40.0,
        has_ornaments: false,
        has_yards: false,
        has_far_walls: false,
        is_solid: false,
    },
    BuildingDetail {
        smallest_box_m: 15.0,
        smallest_outline_m: 60.0,
        has_ornaments: false,
        has_yards: false,
        has_far_walls: false,
        is_solid: false,
    },
];

pub fn notes_folder(regions: &Path) -> PathBuf {
    std::env::var_os("EARTH_BUILDINGS_OF_NOTE").map_or_else(
        || regions.to_path_buf(),
        |data| PathBuf::from(data).join("regions"),
    )
}

pub fn lots_folder(regions: &Path) -> PathBuf {
    std::env::var_os("EARTH_LOTS").map_or_else(
        || regions.to_path_buf(),
        |data| PathBuf::from(data).join("regions"),
    )
}

pub fn data_folder(regions: &Path) -> PathBuf {
    std::env::var_os("EARTH_BUILDING_HEIGHTS").map_or_else(
        || regions.to_path_buf(),
        |data| PathBuf::from(data).join("regions"),
    )
}

pub fn raised_ground(
    details: &CityDetailsStore,
    tile: TileId,
) -> Result<Option<RaisedGround>, DataError> {
    if !details.covers(tile) {
        return Ok(None);
    }
    Ok(Some(RaisedGround::new(tile, &details.load(tile)?)))
}

impl TileSource for CityBuildings {
    type Block = BuildingBlock;

    fn reaches_m(&self) -> &'static [f64] {
        &REACHES_M
    }

    fn covers(&self, tile: TileId) -> bool {
        self.store.covers(tile)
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
        let mut content = self.store.load(tile)?;
        content
            .buildings
            .retain(|building| !self.replaced.contains(&building.id));
        let raised = raised_ground(&self.details, tile)?;
        let mesh = BuildingMesh::build(
            tile,
            &content.buildings,
            DETAILS[detail],
            self.style_book(),
            |latitude, longitude| {
                let terrain_m = ground_m(latitude, longitude);
                raised.as_ref().map_or(terrain_m, |raised| {
                    raised.height_m(latitude, longitude, terrain_m)
                })
            },
        );
        let mut block = BuildingBlock::upload(gpu, &mesh);
        if detail < DETAILS_WITH_WALLS
            && let Some(block) = &mut block
        {
            block.walls = Some(Arc::new(WallSet::of(&mesh)));
        }
        Ok(block)
    }
}
