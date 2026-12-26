use super::super::code::{IRON_FENCE_FINISH, Role};
use crate::buildings::houses::{Finish, draw, pick};
use crate::buildings::{HouseBook, LotKind, SurfaceColor};

const EARTH: [u8; 3] = [146, 112, 82];
const CEMENT: [u8; 3] = [160, 154, 142];
const GRASS: [u8; 3] = [92, 112, 56];
const HEDGE: SurfaceColor = SurfaceColor([62, 90, 44]);
const IRON: [SurfaceColor; 3] = [
    SurfaceColor([40, 42, 46]),
    SurfaceColor([214, 212, 204]),
    SurfaceColor([44, 74, 62]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Floor {
    Earth,
    Cement,
    Grass,
}

#[derive(Clone, Copy, Debug)]
pub(in super::super) struct LotStyle {
    pub height_m: f64,
    pub role: Role,
    pub finish: u16,
    pub wall: SurfaceColor,
    pub gate: SurfaceColor,
    pub floor: Floor,
}

impl Floor {
    pub(in super::super) fn color(self) -> SurfaceColor {
        SurfaceColor(match self {
            Self::Earth => EARTH,
            Self::Cement => CEMENT,
            Self::Grass => GRASS,
        })
    }

    pub(in super::super) fn code(self) -> u16 {
        self as u16
    }
}

impl LotStyle {
    pub(in super::super) fn of(kind: LotKind, seed: u32, book: &HouseBook) -> Self {
        let roll = draw(seed, 41) % 100;
        let ground = draw(seed, 42) % 100;
        let mix = |shares: [u32; 2]| {
            if ground < shares[0] {
                Floor::Earth
            } else if ground < shares[0] + shares[1] {
                Floor::Cement
            } else {
                Floor::Grass
            }
        };
        let (heights, finish, floor): (&[f64], Finish, Floor) = match kind {
            LotKind::Popular => (
                &[1.9, 2.1, 2.3],
                split(roll, [50, 30], Finish::Brick),
                mix([35, 55]),
            ),
            LotKind::Middle => (
                &[2.1, 2.4, 2.7],
                split(roll, [60, 25], Finish::Ceramic),
                mix([10, 45]),
            ),
            LotKind::Sparse => (
                &[1.3, 1.6, 1.9],
                split(roll, [50, 30], Finish::Brick),
                mix([55, 0]),
            ),
            LotKind::OldCentre => (&[2.4, 2.8], Finish::Plaster, Floor::Cement),
            LotKind::Vacant => (
                &[1.8, 2.1],
                split(roll, [40, 30], Finish::Brick),
                mix([60, 0]),
            ),
            LotKind::MappedWall => (
                &[2.2],
                split(roll, [60, 20], Finish::Plaster),
                Floor::Cement,
            ),
            LotKind::MappedFence => (&[1.8], Finish::Paint, Floor::Cement),
            LotKind::MappedHedge => (&[1.4], Finish::Paint, Floor::Cement),
        };
        let has_iron = match kind {
            LotKind::MappedFence => true,
            LotKind::Middle => roll >= 85,
            LotKind::Sparse => roll >= 80,
            _ => false,
        };
        let wall = if kind == LotKind::MappedHedge {
            HEDGE
        } else if has_iron {
            pick(&IRON, seed, 43)
        } else {
            book.wall(finish, seed)
        };
        Self {
            height_m: pick(heights, seed, 44),
            role: if has_iron { Role::Gate } else { Role::Plain },
            finish: if has_iron {
                IRON_FENCE_FINISH
            } else {
                finish as u16
            },
            wall,
            gate: pick(&book.gates, seed, 12),
            floor,
        }
    }
}

fn split(roll: u32, [paint, other]: [u32; 2], second: Finish) -> Finish {
    if roll < paint {
        Finish::Paint
    } else if roll < paint + other {
        second
    } else {
        Finish::Plaster
    }
}
