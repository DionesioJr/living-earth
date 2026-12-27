use bytemuck::{Pod, Zeroable};
use glam::DVec2;

use super::mesh::Site;
use crate::vector_tiles::LongitudeLatitude;

const SAG_PER_METRE: f64 = 0.016;
const PIECES: usize = 8;
const EARTH_DIAMETER_M: f64 = 2.0 * 6_371_000.0;
const LINES: [[f64; 3]; 3] = [[0.14, 6.75, 0.016], [-0.14, 6.6, 0.012], [0.0, 5.6, 0.028]];

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct WireVertex {
    pub position: [f32; 3],
    pub ground: f32,
    pub along: [f32; 3],
    pub half_width: f32,
}

pub fn string(site: &Site, spans: &[[LongitudeLatitude; 2]]) -> Vec<WireVertex> {
    let mut vertices = Vec::new();
    for span in spans {
        let ends = site.flatten(span);
        let [start, end] = [ends[0], ends[1]];
        let length = start.distance(end);
        if length < 1.0 {
            continue;
        }
        let across = (end - start).perp() / length;
        let grounds = [site.ground(start), site.ground(end)];
        for [aside, height, width] in LINES {
            line(
                &mut vertices,
                [start + across * aside, end + across * aside],
                grounds,
                height,
                width / 2.0,
            );
        }
    }
    vertices
}

pub(super) fn line(
    vertices: &mut Vec<WireVertex>,
    [start, end]: [DVec2; 2],
    [first_ground, last_ground]: [f64; 2],
    height: f64,
    half_width: f64,
) {
    let sag = start.distance(end) * SAG_PER_METRE;
    let point = |share: f64| {
        let at = start.lerp(end, share);
        let above =
            height - 4.0 * sag * share * (1.0 - share) - at.length_squared() / EARTH_DIAMETER_M;
        let ground = first_ground + (last_ground - first_ground) * share;
        (at.extend(above).as_vec3(), ground as f32)
    };
    for piece in 0..PIECES {
        let [a, b] = [piece, piece + 1].map(|step| point(step as f64 / PIECES as f64));
        let along = (b.0 - a.0).to_array();
        let corner = |(position, ground): (glam::Vec3, f32), side: f32| WireVertex {
            position: position.to_array(),
            ground,
            along,
            half_width: half_width as f32 * side,
        };
        vertices.extend([
            corner(a, -1.0),
            corner(b, -1.0),
            corner(b, 1.0),
            corner(a, -1.0),
            corner(b, 1.0),
            corner(a, 1.0),
        ]);
    }
}
