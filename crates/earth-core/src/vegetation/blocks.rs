use bytemuck::{Pod, Zeroable};
use glam::DVec3;

use super::{
    GRID_CELLS, Species, TALLEST_TREE_M, Tree, UNKNOWN_TREE_HEIGHT_M, WIDEST_CROWN_RADIUS_M,
};
use crate::geodesy::Geodetic;
use crate::tile::TileId;

const SLOPE_CELLS: f64 = 2.0;
const CHUNK_CELLS: f64 = 16.0;
const LATTICE_STEPS: usize = 64;
const GROUP_MARGIN_M: f64 = 24.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TreeInstance {
    pub position: [i16; 3],
    pub turn: i16,
    pub height: u8,
    pub crown_radius: u8,
    pub species: u8,
    pub variation: u8,
    pub ground_slope: [i8; 2],
    pub unused: [i8; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeGroup {
    pub species: Species,
    pub first: u32,
    pub count: u32,
    pub middle: DVec3,
    pub radius_m: f64,
}

pub struct TreeBlock {
    pub groups: Vec<TreeGroup>,
    pub center: DVec3,
    pub axes: [DVec3; 3],
    pub reach: DVec3,
    pub trees: Vec<TreeInstance>,
}

impl TreeBlock {
    pub fn build(tile: TileId, trees: &[Tree], ground_m: impl Fn(f64, f64) -> f64) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let lattice: Vec<DVec3> = (0..=LATTICE_STEPS)
            .flat_map(|row| (0..=LATTICE_STEPS).map(move |column| (column, row)))
            .map(|(column, row)| {
                let latitude = bounds.latitude(row as f64 / LATTICE_STEPS as f64);
                let longitude = bounds.longitude(column as f64 / LATTICE_STEPS as f64);
                let on_ellipsoid = Geodetic::new(latitude, longitude, 0.0).to_ecef();
                let position = frame.from_ecef(on_ellipsoid);
                position.with_z(ground_m(latitude, longitude))
            })
            .collect();
        let on_ground = |column: f64, row: f64| {
            let steps = LATTICE_STEPS as f64 / GRID_CELLS as f64;
            let (x, y) = (column * steps, row * steps);
            let west = (x as usize).min(LATTICE_STEPS - 1);
            let north = (y as usize).min(LATTICE_STEPS - 1);
            let at = |east: usize, south: usize| {
                lattice[(north + south) * (LATTICE_STEPS + 1) + west + east]
            };
            let across = x - west as f64;
            at(0, 0)
                .lerp(at(1, 0), across)
                .lerp(at(0, 1).lerp(at(1, 1), across), y - north as f64)
        };
        let key = |tree: &Tree| {
            (
                (tree.row / CHUNK_CELLS) as i32,
                (tree.column / CHUNK_CELLS) as i32,
                tree.species,
            )
        };
        let shuffled = |tree: &Tree| (tree.variation * 977.0).fract();
        let mut trees = trees.to_vec();
        trees.sort_by(|a, b| {
            key(a)
                .cmp(&key(b))
                .then_with(|| shuffled(a).total_cmp(&shuffled(b)))
        });
        let positions: Vec<DVec3> = trees
            .iter()
            .map(|tree| on_ground(tree.column, tree.row))
            .collect();
        let reach = positions
            .iter()
            .fold(DVec3::ONE, |reach, position| reach.max(position.abs()));
        let mut groups = Vec::new();
        let mut first = 0;
        for group in trees.chunk_by(|a, b| key(a) == key(b)) {
            let inside = &positions[first..first + group.len()];
            let low = inside.iter().copied().fold(inside[0], DVec3::min);
            let high = inside.iter().copied().fold(inside[0], DVec3::max);
            let middle = (low + high) / 2.0;
            groups.push(TreeGroup {
                species: group[0].species,
                first: first as u32,
                count: group.len() as u32,
                middle,
                radius_m: middle.distance(high) + GROUP_MARGIN_M,
            });
            first += group.len();
        }
        let trees = trees
            .iter()
            .zip(&positions)
            .map(|(tree, position)| {
                let toward_center = |place: f64| {
                    if place < GRID_CELLS as f64 / 2.0 {
                        SLOPE_CELLS
                    } else {
                        -SLOPE_CELLS
                    }
                };
                let to_side =
                    on_ground(tree.column + toward_center(tree.column), tree.row) - *position;
                let to_front =
                    on_ground(tree.column, tree.row + toward_center(tree.row)) - *position;
                TreeInstance {
                    position: (*position / reach).to_array().map(signed_fraction),
                    turn: signed_fraction(tree.variation * 2.0 - 1.0),
                    height: fraction(
                        tree.source_height_m.unwrap_or(UNKNOWN_TREE_HEIGHT_M) / TALLEST_TREE_M,
                    ),
                    crown_radius: fraction(tree.crown_radius_m / WIDEST_CROWN_RADIUS_M),
                    species: tree.species as u8,
                    variation: fraction(tree.variation),
                    ground_slope: [to_side.z / to_side.x, to_front.z / to_front.y]
                        .map(|slope| (slope.clamp(-1.0, 1.0) * f64::from(i8::MAX)).round() as i8),
                    unused: [0; 2],
                }
            })
            .collect();
        Self {
            groups,
            center: frame.origin,
            axes: [frame.east, frame.north, frame.up],
            reach,
            trees,
        }
    }
}

fn signed_fraction(value: f64) -> i16 {
    (value.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16
}

fn fraction(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * f64::from(u8::MAX)).round() as u8
}
