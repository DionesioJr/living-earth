use super::{Building, StyleBook};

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
const TALLEST_ESTATE_M: f64 = 16.0;
const CIVIC_KINDS: [&str; 10] = [
    "cathedral",
    "chapel",
    "church",
    "civic",
    "government",
    "hospital",
    "public",
    "religious",
    "school",
    "temple",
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
    Described,
}

#[derive(Clone, Copy, Debug)]
pub struct Facade {
    pub kind: FacadeKind,
    pub floors: u32,
    pub height_dm: u16,
    pub seed: u32,
    pub style: u16,
}

impl Facade {
    pub fn of(building: &Building, footprint_m2: f64) -> Self {
        let seed = hash(&building.id);
        let Some(height) = building.height_m() else {
            return Self {
                kind: FacadeKind::Plain,
                floors: 1,
                height_dm: 0,
                seed,
                style: 0,
            };
        };
        let floors = building
            .floors
            .filter(|floors| *floors > 0)
            .unwrap_or_else(|| (height / FLOOR_HEIGHT_M).round().max(1.0) as u32);
        let tag = building.kind.as_deref();
        let is_warehouse = SHED_KINDS.contains(&tag.unwrap_or_default())
            || (footprint_m2 >= 800.0 && height <= 13.0);
        let style = match &building.design {
            Some(design) => design.style,
            None if is_warehouse => StyleBook::warehouse(),
            None => StyleBook::generic(height, seed >> 16),
        };
        Self {
            kind: if building.is_historic {
                FacadeKind::Described
            } else if building.block.is_some() && height <= TALLEST_ESTATE_M {
                FacadeKind::House
            } else {
                kind(tag, height, footprint_m2, seed)
            },
            floors: floors.min(MOST_FLOORS),
            height_dm: (height * 10.0).round().clamp(0.0, f64::from(u16::MAX)) as u16,
            seed,
            style,
        }
    }

    pub fn packed(self) -> u16 {
        if self.kind == FacadeKind::Described {
            return (FacadeKind::Described as u16)
                | (self.style << 3)
                | (((self.seed >> 8) as u16 & 63) << 10);
        }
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
        if footprint_m2 <= 300.0 && !CIVIC_KINDS.contains(&tag) {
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
