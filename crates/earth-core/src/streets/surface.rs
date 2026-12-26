use crate::vector_tiles::{CycleLane, Street, StreetClass};

const OUTER_WEAR: i8 = 1;
const MOST_WEAR: i8 = 3;
const CYCLE_LEFT_BIT: u32 = 1 << 2;
const CYCLE_RIGHT_BIT: u32 = 1 << 3;
const ESTIMATED_BIT: u32 = 1 << 4;
const HIGHWAY_BIT: u32 = 1 << 5;
const SEED_SHIFT: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i8)]
pub enum StreetSurface {
    Sidewalk = -1,
    Asphalt = 0,
    Concrete = 1,
    Sett = 2,
    Block = 3,
    Earth = 4,
    Gravel = 5,
}

impl StreetSurface {
    pub fn of(class: StreetClass, tag: Option<&str>) -> Self {
        let unknown = match class {
            StreetClass::Track | StreetClass::Path => Self::Earth,
            StreetClass::Pedestrian | StreetClass::LivingStreet | StreetClass::Cycleway => {
                Self::Block
            }
            _ => Self::Asphalt,
        };
        match tag {
            Some("asphalt" | "chipseal") => Self::Asphalt,
            Some("concrete" | "concrete:plates" | "concrete:lanes") => Self::Concrete,
            Some("sett" | "cobblestone" | "unhewn_cobblestone") => Self::Sett,
            Some("paving_stones" | "grass_paver") => Self::Block,
            Some(
                "unpaved" | "compacted" | "dirt" | "earth" | "ground" | "mud" | "sand" | "clay"
                | "dirt/sand" | "grass",
            ) => Self::Earth,
            Some("gravel" | "fine_gravel" | "pebblestone") => Self::Gravel,
            Some("paved") if unknown == Self::Earth => Self::Block,
            _ => unknown,
        }
    }

    pub fn takes_paint(self) -> bool {
        matches!(self, Self::Asphalt | Self::Concrete)
    }
}

fn is_highway(class: StreetClass) -> bool {
    matches!(
        class,
        StreetClass::Motorway
            | StreetClass::MotorwayLink
            | StreetClass::Trunk
            | StreetClass::TrunkLink
    )
}

fn wear_of(street: &Street) -> u32 {
    let by_class = match street.class {
        class if is_highway(class) => 0,
        StreetClass::Primary | StreetClass::PrimaryLink | StreetClass::Busway => 0,
        StreetClass::Secondary
        | StreetClass::SecondaryLink
        | StreetClass::Tertiary
        | StreetClass::TertiaryLink => 1,
        _ => 2,
    };
    let outer = if street.marks.outskirts {
        OUTER_WEAR
    } else {
        0
    };
    let by_smoothness = match street.marks.smoothness.as_deref() {
        Some("excellent") => -MOST_WEAR,
        Some("good") => -1,
        Some("bad" | "very_bad" | "horrible" | "very_horrible" | "impassable") => 1,
        _ => 0,
    };
    (by_class + outer + by_smoothness).clamp(0, MOST_WEAR) as u32
}

pub fn cycle_lanes(street: &Street, surface: StreetSurface) -> u32 {
    if !surface.takes_paint() {
        return 0;
    }
    let painted = |side: Option<CycleLane>| side == Some(CycleLane::Lane);
    let left = u32::from(painted(street.marks.cycle_left)) * CYCLE_LEFT_BIT;
    let right = u32::from(painted(street.marks.cycle_right)) * CYCLE_RIGHT_BIT;
    left | right
}

pub fn look_of(street: &Street) -> u32 {
    let scrambled = (street.id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let seed = (scrambled >> 48) as u32;
    let estimated = u32::from(street.marks.surface_estimated) * ESTIMATED_BIT;
    let highway = u32::from(is_highway(street.class)) * HIGHWAY_BIT;
    wear_of(street) | estimated | highway | (seed << SEED_SHIFT)
}

pub fn is_estimated(look: u32) -> bool {
    look & ESTIMATED_BIT != 0
}

pub fn has_cycle_lane(look: u32) -> bool {
    look & (CYCLE_LEFT_BIT | CYCLE_RIGHT_BIT) != 0
}
