use glam::DVec2;

use super::builder::{
    ARC_MOSAIC, AZULEJO, Builder, COBBLES, CONCRETE, Color, DIAGONAL_GREY, FAN_SETTS, GRAIN, GRASS,
    GROOVED, HERRINGBONE, MOSAIC, PAVERS, PINK_GRANITE, PLAIN, PLANKS, PORTUGUESE_STONE, RIPPLES,
    ROAD_CONCRETE, ROAD_PAINT, ROCK, ROSY_SETTS, SCROLLS, SLABS, SQUARE_BORDER, WET_CONCRETE,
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
const FLUSH_ABOVE_STREET_M: f64 = 0.03;
const PAINT_ABOVE_STREET_M: f64 = 0.045;
const RAIL_PROUD_M: f64 = 0.012;
const CAUSEWAY_FOOT_M: f64 = 3.0;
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
        FloorKind::Paint if order > 0 => street_lift(order) + PAINT_ABOVE_STREET_M,
        FloorKind::Paint => 0.455,
        FloorKind::SquareBorder | FloorKind::Azulejo => 0.462,
        FloorKind::DiagonalGrey | FloorKind::Grooved | FloorKind::RosySett => 0.458,
        FloorKind::Rubble | FloorKind::SettFan | FloorKind::MosaicArc | FloorKind::WetConcrete => {
            1.32
        }
        FloorKind::Shoal => 0.05,
        FloorKind::Herringbone => street_lift(order) + FLUSH_ABOVE_STREET_M,
        FloorKind::Causeway => 1.3,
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
        FloorKind::MarcoZero => ([0.36, 0.235, 0.205], PINK_GRANITE, FINE_M),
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
        FloorKind::SquareBorder => ([0.27, 0.265, 0.255], SQUARE_BORDER, FINE_M),
        FloorKind::Azulejo => ([0.45, 0.47, 0.5], AZULEJO, FINE_M),
        FloorKind::DiagonalGrey => ([0.24, 0.235, 0.225], DIAGONAL_GREY, FINE_M),
        FloorKind::Grooved => ([0.30, 0.29, 0.27], GROOVED, FINE_M),
        FloorKind::RosySett => ([0.29, 0.18, 0.155], ROSY_SETTS, FINE_M),
        FloorKind::Herringbone => ([0.23, 0.23, 0.225], HERRINGBONE, FINE_M),
        FloorKind::Causeway => ([0.34, 0.32, 0.28], ROAD_CONCRETE, FINE_M),
        FloorKind::SettFan => ([0.19, 0.165, 0.14], FAN_SETTS, FINE_M),
        FloorKind::MosaicArc => ([0.45, 0.39, 0.29], ARC_MOSAIC, FINE_M),
        FloorKind::WetConcrete => ([0.21, 0.175, 0.12], WET_CONCRETE, FINE_M),
        FloorKind::Shoal => ([0.070, 0.055, 0.042], ROCK, COARSE_M),
        FloorKind::Rubble => ([0.17, 0.145, 0.10], GRAIN, FINE_M),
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

fn first_side(rings: &[Vec<DVec2>]) -> (DVec2, DVec2) {
    let ring = rings.first().map(Vec::as_slice).unwrap_or_default();
    match ring {
        [start, end, ..] => ((*end - *start).normalize_or(DVec2::X), *start),
        _ => (DVec2::X, DVec2::ZERO),
    }
}

pub fn pave(builder: &mut Builder, site: &Site, floors: &[Floor]) {
    for floor in floors {
        let rings: Vec<Vec<DVec2>> = floor.rings.iter().map(|ring| site.flatten(ring)).collect();
        let (color, mut material, longest_m) = look(floor.kind);
        if floor.kind == FloorKind::Paint && floor.order > 0 {
            material = ROAD_PAINT;
        }
        let lift = lift(floor.kind, floor.order);
        let (along, edge) = match material {
            SCROLLS | ROAD_CONCRETE => (longest_side(&rings), DVec2::ZERO),
            SQUARE_BORDER | AZULEJO => first_side(&rings),
            _ => (DVec2::X, DVec2::ZERO),
        };
        let is_band = matches!(material, SQUARE_BORDER | AZULEJO);
        let across = |at: DVec2| {
            let offset = (at - edge).dot(along.perp());
            if is_band { offset.abs() } else { offset }
        };
        builder.flat_mapped(
            &rings,
            longest_m,
            &|at| site.point(at, lift),
            &|at| DVec2::new(at.dot(along), across(at)),
            color,
            material,
        );
        let depth = if floor.kind == FloorKind::Causeway {
            lift + CAUSEWAY_FOOT_M
        } else {
            lift
        };
        if floor.kind == FloorKind::Paint {
            continue;
        }
        for ring in &rings {
            builder.skirt(
                ring,
                longest_m,
                &|at| site.point(at, lift),
                depth,
                color,
                material,
            );
        }
    }
}
