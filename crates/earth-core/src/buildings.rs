mod facade;
mod mesh;
mod outline;
mod store;

pub use facade::{Facade, FacadeKind};
pub use mesh::{BuildingDetail, BuildingMesh, BuildingVertex};
pub use store::{
    Building, BuildingMetadata, BuildingStore, BuildingTile, ColorMetadata, SurfaceColor,
};

pub const UNKNOWN_HEIGHT_M: f64 = 3.0;
const FOUNDATION_M: f64 = 3.0;

#[cfg(test)]
mod tests;
