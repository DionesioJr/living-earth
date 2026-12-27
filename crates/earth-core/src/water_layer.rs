mod area;
mod atlas;
mod canvas;
mod image;
mod mouths;
mod names;
mod painting;

pub use atlas::WaterAtlas;
pub use image::WaterImage;
pub use names::WaterName;
pub use painting::Painted;

pub const WATER_TEXELS: usize = 512;

pub const SEA_UNKNOWN: u8 = 191;

const MAIN_WORLD_RANK: u32 = 3;

#[cfg(test)]
mod tests;
