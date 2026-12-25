use glam::DVec2;

use super::builder::{Builder, COBBLES, CONCRETE, Color, PAVERS, SLABS};
use super::mesh::Site;
use super::{Floor, FloorKind};

pub const URBAN_LIFT_M: f64 = 0.33;
pub const PLAZA_LIFT_M: f64 = 0.44;
pub const MARCO_ZERO_LIFT_M: f64 = 0.45;
const STREET_LIFT_M: f64 = 0.35;
const STREET_LIFT_BY_CLASS_M: f64 = 0.35;
const HIGHEST_STREET_ORDER: f64 = 17.0;
const ABOVE_STREET_M: f64 = 0.1;
const COARSE_M: f64 = 10.0;
const FINE_M: f64 = 7.0;

pub fn lift(kind: FloorKind, order: u8) -> f64 {
    match kind {
        FloorKind::Urban => URBAN_LIFT_M,
        FloorKind::Plaza => PLAZA_LIFT_M,
        FloorKind::MarcoZero => MARCO_ZERO_LIFT_M,
        FloorKind::Paver | FloorKind::Sett => {
            STREET_LIFT_M
                + STREET_LIFT_BY_CLASS_M * f64::from(order) / HIGHEST_STREET_ORDER
                + ABOVE_STREET_M
        }
    }
}

fn look(kind: FloorKind) -> (Color, u8, f64) {
    match kind {
        FloorKind::Urban => ([0.27, 0.255, 0.23], CONCRETE, COARSE_M),
        FloorKind::Plaza => ([0.46, 0.43, 0.37], SLABS, FINE_M),
        FloorKind::MarcoZero => ([0.45, 0.29, 0.24], SLABS, FINE_M),
        FloorKind::Paver => ([0.30, 0.26, 0.22], PAVERS, FINE_M),
        FloorKind::Sett => ([0.17, 0.16, 0.15], COBBLES, FINE_M),
    }
}

pub fn pave(builder: &mut Builder, site: &Site, floors: &[Floor]) {
    for floor in floors {
        let rings: Vec<Vec<DVec2>> = floor.rings.iter().map(|ring| site.flatten(ring)).collect();
        let (color, material, longest_m) = look(floor.kind);
        let lift = lift(floor.kind, floor.order);
        builder.flat(
            &rings,
            longest_m,
            &|at| site.point(at, lift),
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
