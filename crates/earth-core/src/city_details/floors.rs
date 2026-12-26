use glam::DVec2;

use super::builder::{
    Builder, COBBLES, CONCRETE, Color, GRAIN, GRASS, MOSAIC, PAVERS, PLAIN, PLANKS,
    PORTUGUESE_STONE, RIPPLES, SCROLLS, SLABS,
};
use super::mesh::Site;
use super::{Floor, FloorKind};

pub const URBAN_LIFT_M: f64 = 0.33;
pub const PLAZA_LIFT_M: f64 = 0.44;
pub const MARCO_ZERO_LIFT_M: f64 = 0.45;
const STREET_LIFT_M: f64 = 0.35;
const STREET_LIFT_BY_CLASS_M: f64 = 0.35;
const HIGHEST_STREET_ORDER: f64 = 17.0;
const ABOVE_STREET_M: f64 = 0.1;
const RAIL_PROUD_M: f64 = 0.012;
const COARSE_M: f64 = 10.0;
const FINE_M: f64 = 7.0;

pub fn lift(kind: FloorKind, order: u8) -> f64 {
    match kind {
        FloorKind::Urban => URBAN_LIFT_M,
        FloorKind::Plaza => PLAZA_LIFT_M,
        FloorKind::MarcoZero => MARCO_ZERO_LIFT_M,
        FloorKind::Paver | FloorKind::Sett => street_lift(order) + ABOVE_STREET_M,
        FloorKind::Rail => street_lift(order) + ABOVE_STREET_M + RAIL_PROUD_M,
        FloorKind::Portuguese | FloorKind::PortuguesePlain => 0.448,
        FloorKind::PortugueseScrolls => 0.449,
        FloorKind::Earth => 0.37,
        FloorKind::Lawn => 0.38,
        FloorKind::Bed => 0.385,
        FloorKind::Sand | FloorKind::Water | FloorKind::CourtGrass => 0.40,
        FloorKind::Rubber | FloorKind::CourtSand => 0.41,
        FloorKind::Court => 0.42,
        FloorKind::WalkConcrete
        | FloorKind::WalkAsphalt
        | FloorKind::WalkPavers
        | FloorKind::WalkStone
        | FloorKind::WalkGravel => 0.445,
        FloorKind::Paint => 0.455,
        FloorKind::Deck => 0.50,
    }
}

pub fn street_lift(order: u8) -> f64 {
    STREET_LIFT_M + STREET_LIFT_BY_CLASS_M * f64::from(order) / HIGHEST_STREET_ORDER
}

fn look(kind: FloorKind) -> (Color, u8, f64) {
    match kind {
        FloorKind::Urban => ([0.27, 0.255, 0.23], CONCRETE, COARSE_M),
        FloorKind::Plaza => ([0.46, 0.43, 0.37], SLABS, FINE_M),
        FloorKind::MarcoZero => ([0.45, 0.29, 0.24], SLABS, FINE_M),
        FloorKind::Paver => ([0.30, 0.26, 0.22], PAVERS, FINE_M),
        FloorKind::Sett => ([0.17, 0.16, 0.15], COBBLES, FINE_M),
        FloorKind::Portuguese => ([0.55, 0.53, 0.47], PORTUGUESE_STONE, FINE_M),
        FloorKind::PortuguesePlain => ([0.50, 0.48, 0.43], MOSAIC, FINE_M),
        FloorKind::PortugueseScrolls => ([0.60, 0.58, 0.51], SCROLLS, FINE_M),
        FloorKind::Rail => ([0.085, 0.07, 0.06], PLAIN, FINE_M),
        FloorKind::Lawn => ([0.085, 0.165, 0.035], GRASS, COARSE_M),
        FloorKind::CourtGrass => ([0.07, 0.19, 0.045], GRASS, COARSE_M),
        FloorKind::Bed => ([0.11, 0.065, 0.035], GRAIN, FINE_M),
        FloorKind::Earth => ([0.27, 0.17, 0.095], GRAIN, COARSE_M),
        FloorKind::Sand | FloorKind::CourtSand => ([0.52, 0.43, 0.27], GRAIN, FINE_M),
        FloorKind::Rubber => ([0.20, 0.09, 0.07], GRAIN, FINE_M),
        FloorKind::Water => ([0.025, 0.075, 0.06], RIPPLES, FINE_M),
        FloorKind::Deck => ([0.21, 0.12, 0.055], PLANKS, FINE_M),
        FloorKind::Court => ([0.27, 0.29, 0.29], GRAIN, FINE_M),
        FloorKind::Paint => ([0.75, 0.74, 0.69], PLAIN, FINE_M),
        FloorKind::WalkConcrete => ([0.44, 0.41, 0.35], CONCRETE, FINE_M),
        FloorKind::WalkAsphalt => ([0.075, 0.077, 0.08], GRAIN, FINE_M),
        FloorKind::WalkPavers => ([0.38, 0.27, 0.20], PAVERS, FINE_M),
        FloorKind::WalkStone => ([0.22, 0.21, 0.19], COBBLES, FINE_M),
        FloorKind::WalkGravel => ([0.46, 0.34, 0.20], GRAIN, FINE_M),
    }
}

fn longest_side(rings: &[Vec<DVec2>]) -> DVec2 {
    rings
        .first()
        .into_iter()
        .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
        .map(|(start, end)| *end - *start)
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .and_then(DVec2::try_normalize)
        .unwrap_or(DVec2::X)
}

pub fn pave(builder: &mut Builder, site: &Site, floors: &[Floor]) {
    for floor in floors {
        let rings: Vec<Vec<DVec2>> = floor.rings.iter().map(|ring| site.flatten(ring)).collect();
        let (color, material, longest_m) = look(floor.kind);
        let lift = lift(floor.kind, floor.order);
        let along = if material == SCROLLS {
            longest_side(&rings)
        } else {
            DVec2::X
        };
        builder.flat_mapped(
            &rings,
            longest_m,
            &|at| site.point(at, lift),
            &|at| DVec2::new(at.dot(along), at.dot(along.perp())),
            color,
            material,
        );
        for ring in &rings {
            builder.skirt(
                ring,
                longest_m,
                &|at| site.point(at, lift),
                lift,
                color,
                material,
            );
        }
    }
}
