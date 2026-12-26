mod cut;
mod facade;
mod heritage;
mod houses;
mod lots;
mod mesh;
mod notes;
mod outline;
mod relief;
mod roofs;
mod runs;
mod store;
mod style;

pub use facade::{Facade, FacadeKind};
pub use heritage::Heritage;
pub use houses::{HouseBook, HouseType};
pub use lots::{Lot, LotEdge, LotKind};
pub use mesh::{BuildingDetail, BuildingMesh, BuildingVertex, Stance};
pub use notes::{Design, Notes};
pub use relief::{PROBE_CELLS, Probe, ReliefLimits, ReliefMesh, ReliefVertex, ReliefWall, WallSet};
pub use store::{
    Building, BuildingMetadata, BuildingStore, BuildingTile, ColorMetadata, SurfaceColor,
};
pub use style::{FacadeStyle, MOST_STYLES, StyleBook, StyleRecord};

pub const UNKNOWN_HEIGHT_M: f64 = 3.0;
const FOUNDATION_M: f64 = 3.0;

#[cfg(test)]
mod tests;
