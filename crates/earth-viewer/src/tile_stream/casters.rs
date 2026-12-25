use std::hash::{DefaultHasher, Hash, Hasher};

use glam::DVec3;

use super::{TILE_RADIUS_M, TileSource, TileStream, tile_center};

pub struct Casters<'a, B> {
    pub blocks: Vec<(DVec3, &'a B)>,
    pub signature: u64,
}

impl<S: TileSource> TileStream<S> {
    pub fn casters(&self, eye: DVec3, within_m: f64) -> Casters<'_, S::Block> {
        let mut casters = Casters {
            blocks: Vec::new(),
            signature: 0,
        };
        for (job, version) in &self.versions {
            let center = tile_center(job.0);
            if version.last_used != self.frame || center.distance(eye) > within_m + TILE_RADIUS_M {
                continue;
            }
            if let Some(block) = &version.block {
                let mut hasher = DefaultHasher::new();
                job.hash(&mut hasher);
                casters.signature = casters.signature.wrapping_add(hasher.finish());
                casters.blocks.push((center, block));
            }
        }
        casters
    }
}
