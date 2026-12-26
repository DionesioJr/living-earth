mod blocks;
mod habitat;
mod paving;
mod plant_library;
mod planting;
mod raster;
mod store;
#[cfg(test)]
mod tests;

pub use self::blocks::{TreeBlock, TreeGroup, TreeInstance};
pub use self::habitat::{Ground, Habitat, HabitatSources, ObservedGround};
pub use self::paving::{Paving, PavingSources};
pub use self::plant_library::{PLANT_VERTEX_BYTES, PlantLibrary, PlantModel, PlantModels};
pub use self::planting::{Tree, VegetationDetail, VegetationGrid, WIDEST_CROWN_RADIUS_M};
pub use self::store::{HeightOrigin, Palm, VegetationMetadata, VegetationStore};

pub const UNKNOWN_TREE_HEIGHT_M: f64 = 5.0;
pub const TALLEST_TREE_M: f64 = 64.0;
pub const TREE_VARIANTS: u8 = 5;
const GRID_CELLS: usize = 256;
const GRID_BYTES: usize = GRID_CELLS * GRID_CELLS;
const UNKNOWN_HEIGHT: u8 = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Species {
    Mango,
    Oiti,
    Ficus,
    Flamboyant,
    Mangrove,
    Palm,
}

impl Species {
    pub const ALL: [Self; 6] = [
        Self::Mango,
        Self::Oiti,
        Self::Ficus,
        Self::Flamboyant,
        Self::Mangrove,
        Self::Palm,
    ];

    fn crown_form(self) -> f64 {
        match self {
            Self::Mango => 1.1,
            Self::Oiti => 0.9,
            Self::Ficus => 1.2,
            Self::Flamboyant => 1.35,
            Self::Mangrove => 0.85,
            Self::Palm => 1.0,
        }
    }
}
