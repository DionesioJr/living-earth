use super::Building;

const FLOOR_HEIGHT_M: f64 = 3.0;
const MOST_FLOORS: u32 = 127;
const SHED_KINDS: [&str; 8] = [
    "industrial",
    "warehouse",
    "hangar",
    "shed",
    "garages",
    "carport",
    "greenhouse",
    "roof",
];
const HOUSE_KINDS: [&str; 4] = ["house", "detached", "bungalow", "allotment_house"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FacadeKind {
    Plain,
    BalconyTower,
    GlassOffice,
    OldLowRise,
    House,
    Shed,
    RibbonTower,
    Historic,
}

#[derive(Clone, Copy, Debug)]
pub struct Facade {
    pub kind: FacadeKind,
    pub floors: u32,
    pub height_dm: u16,
    pub seed: u32,
}

impl Facade {
    pub fn of(building: &Building, footprint_m2: f64) -> Self {
        let seed = hash(&building.id);
        let Some(height) = building.source_height_m else {
            return Self {
                kind: FacadeKind::Plain,
                floors: 1,
                height_dm: 0,
                seed,
            };
        };
        let floors = building
            .floors
            .filter(|floors| *floors > 0)
            .unwrap_or_else(|| (height / FLOOR_HEIGHT_M).round().max(1.0) as u32);
        Self {
            kind: match kind(building.kind.as_deref(), height, footprint_m2, seed) {
                FacadeKind::House | FacadeKind::OldLowRise if building.is_historic => {
                    FacadeKind::Historic
                }
                found => found,
            },
            floors: floors.min(MOST_FLOORS),
            height_dm: (height * 10.0).round().clamp(0.0, f64::from(u16::MAX)) as u16,
            seed,
        }
    }

    pub fn packed(self) -> u16 {
        (self.kind as u16) | ((self.floors as u16) << 3) | (((self.seed >> 8) as u16 & 63) << 10)
    }
}

fn kind(tag: Option<&str>, height: f64, footprint_m2: f64, seed: u32) -> FacadeKind {
    let tag = tag.unwrap_or_default();
    let draw = seed % 10;
    if SHED_KINDS.contains(&tag) {
        FacadeKind::Shed
    } else if HOUSE_KINDS.contains(&tag) {
        FacadeKind::House
    } else if matches!(tag, "office" | "commercial") && height >= 15.0 {
        FacadeKind::GlassOffice
    } else if footprint_m2 >= 800.0 && height <= 13.0 {
        FacadeKind::Shed
    } else if height <= 7.5 {
        if footprint_m2 <= 300.0 {
            FacadeKind::House
        } else {
            FacadeKind::OldLowRise
        }
    } else if height < 19.0 {
        FacadeKind::OldLowRise
    } else if matches!(tag, "apartments" | "residential") {
        if draw < 3 {
            FacadeKind::RibbonTower
        } else {
            FacadeKind::BalconyTower
        }
    } else if draw < 2 || (footprint_m2 >= 900.0 && draw < 5) {
        FacadeKind::GlassOffice
    } else if draw < 4 {
        FacadeKind::RibbonTower
    } else {
        FacadeKind::BalconyTower
    }
}

fn hash(id: &str) -> u32 {
    id.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}
