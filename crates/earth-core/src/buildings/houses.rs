use serde::Deserialize;

use super::SurfaceColor;

const HOUSES: &str = include_str!("../../../../assets/facades/houses.json");

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    #[default]
    Any,
    OldTown,
    Estate,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Covering {
    ClayGable,
    ClaySingle,
    FibreSingle,
    Slab,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    Paint,
    Ceramic,
    Brick,
    Plaster,
    Colonial,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HouseType {
    pub name: String,
    #[serde(default)]
    pub zone: Zone,
    weight: u32,
    area_m2: [f64; 2],
    floors: [u32; 2],
    #[serde(default = "any_crowding")]
    crowding: [u8; 2],
    #[serde(default)]
    main_street: bool,
    #[serde(default)]
    pub yard: bool,
    #[serde(default)]
    pub porch: bool,
    #[serde(default)]
    pub stairs: bool,
    #[serde(default)]
    pub shop: bool,
    #[serde(default)]
    pub parapet: bool,
    pub roof: Covering,
    pub front: Finish,
    pub sides: Finish,
    pub tank: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HouseBook {
    paints: Vec<SurfaceColor>,
    ceramics: Vec<SurfaceColor>,
    bricks: Vec<SurfaceColor>,
    plasters: Vec<SurfaceColor>,
    clay: Vec<SurfaceColor>,
    fibre: Vec<SurfaceColor>,
    slab: Vec<SurfaceColor>,
    pub gates: Vec<SurfaceColor>,
    pub tanks: Vec<SurfaceColor>,
    types: Vec<HouseType>,
}

#[derive(Clone, Copy, Debug)]
pub struct HousePlace {
    pub area_m2: f64,
    pub floors: u32,
    pub crowding: u8,
    pub main_street: bool,
    pub zone: Zone,
}

fn any_crowding() -> [u8; 2] {
    [0, 3]
}

pub fn draw(seed: u32, salt: u32) -> u32 {
    let mixed = (seed ^ salt.wrapping_mul(0x9e37_79b9)).wrapping_mul(0x85eb_ca6b);
    let mixed = (mixed ^ (mixed >> 13)).wrapping_mul(0xc2b2_ae35);
    mixed ^ (mixed >> 16)
}

pub fn pick<T: Copy>(list: &[T], seed: u32, salt: u32) -> T {
    list[draw(seed, salt) as usize % list.len()]
}

impl HouseType {
    fn suits(&self, place: &HousePlace) -> bool {
        self.zone == place.zone
            && (self.area_m2[0]..self.area_m2[1]).contains(&place.area_m2)
            && (self.floors[0]..=self.floors[1]).contains(&place.floors)
            && (self.crowding[0]..=self.crowding[1]).contains(&place.crowding)
            && (!self.main_street || place.main_street)
    }
}

impl Default for HouseBook {
    fn default() -> Self {
        serde_json::from_str(HOUSES).expect("embedded house types")
    }
}

impl HouseBook {
    pub fn choose(&self, place: &HousePlace, seed: u32) -> &HouseType {
        let suited: Vec<&HouseType> = self.types.iter().filter(|kind| kind.suits(place)).collect();
        let total: u32 = suited.iter().map(|kind| kind.weight).sum();
        let mut left = draw(seed, 1) % total.max(1);
        for kind in suited {
            if left < kind.weight {
                return kind;
            }
            left -= kind.weight;
        }
        &self.types[0]
    }

    pub fn wall(&self, finish: Finish, seed: u32) -> SurfaceColor {
        match finish {
            Finish::Paint | Finish::Colonial => pick(&self.paints, seed, 2),
            Finish::Ceramic => pick(&self.ceramics, seed, 3),
            Finish::Brick => pick(&self.bricks, seed, 4),
            Finish::Plaster => pick(&self.plasters, seed, 5),
        }
    }

    pub fn covering(&self, covering: Covering, seed: u32) -> SurfaceColor {
        match covering {
            Covering::ClayGable | Covering::ClaySingle => pick(&self.clay, seed, 6),
            Covering::FibreSingle => pick(&self.fibre, seed, 7),
            Covering::Slab => pick(&self.slab, seed, 8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(area_m2: f64, floors: u32, zone: Zone) -> HousePlace {
        HousePlace {
            area_m2,
            floors,
            crowding: 2,
            main_street: false,
            zone,
        }
    }

    #[test]
    fn every_house_has_a_type_and_keeps_it() {
        let book = HouseBook::default();
        for area in [8.0, 40.0, 90.0, 300.0, 2_000.0] {
            for floors in 1..=4 {
                for zone in [Zone::Any, Zone::OldTown, Zone::Estate] {
                    for crowding in 0..=3 {
                        let place = HousePlace {
                            crowding,
                            ..place(area, floors, zone)
                        };
                        let first = &book.choose(&place, 77).name;
                        assert_eq!(first, &book.choose(&place, 77).name);
                    }
                }
            }
        }
        assert_eq!(
            book.choose(&place(90.0, 1, Zone::OldTown), 3).name,
            "colonial"
        );
        assert_eq!(
            book.choose(&place(400.0, 3, Zone::Estate), 3).name,
            "estate"
        );
        assert!(!book.choose(&place(90.0, 1, Zone::Any), 3).shop);
    }
}
