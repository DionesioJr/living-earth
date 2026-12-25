use glam::DVec2;

use super::builder::{Builder, Color, MASONRY, PLAIN};
use super::mesh::Site;
use crate::vector_tiles::LongitudeLatitude;

const STONE: Color = [0.19, 0.16, 0.12];
const COPING: Color = [0.42, 0.39, 0.33];
const FOOT_M: f64 = -3.5;
const TOP_M: f64 = 0.55;
const COPING_WIDTH_M: f64 = 0.7;
const COPING_DEPTH_M: f64 = 0.2;

pub fn build(builder: &mut Builder, site: &Site, quays: &[[LongitudeLatitude; 2]]) {
    for segment in quays {
        let flat = site.flatten(segment);
        let [start, end] = [flat[0], flat[1]];
        if start.distance(end) < 0.05 {
            continue;
        }
        let pieces = (start.distance(end) / 8.0).ceil() as usize;
        for index in 0..pieces {
            let at = |share: usize| start.lerp(end, share as f64 / pieces as f64);
            wall(builder, site, [at(index), at(index + 1)]);
        }
    }
}

fn wall(builder: &mut Builder, site: &Site, [start, end]: [DVec2; 2]) {
    let [a, b] = [start, end].map(|at| site.point(at, TOP_M));
    let below = |point: super::builder::Point| super::builder::Point::new(point.at, 0.0, FOOT_M);
    builder.quad([below(a), below(b), b, a], STONE, MASONRY);
    builder.beam(
        [
            a.raised(-COPING_DEPTH_M / 2.0),
            b.raised(-COPING_DEPTH_M / 2.0),
        ],
        COPING_WIDTH_M,
        COPING_DEPTH_M,
        COPING,
        PLAIN,
    );
}
