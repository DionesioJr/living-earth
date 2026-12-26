use bytemuck::{Pod, Zeroable};
use earth_core::geodesy::Geodetic;
use earth_core::tile::TileId;
use earth_core::vegetation::{Ground, PlantModels};
use glam::DVec3;

use super::choice::{Dice, Patches, mixed, noise};
use super::scatter::{CHUNK_LEVELS_BELOW, PlantInstance, Site, bushes, plant_size};
use super::species::Plant;

pub const CARPET_LEVELS_BELOW: u8 = 4;
const CELLS: usize = 32;
const LEAFY: u8 = 0;
const FALLEN: u8 = 1;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct CarpetCell {
    pub place: [f32; 4],
    pub heights: [f32; 4],
    pub span: [f32; 2],
    pub color: [u8; 4],
    pub coverage: [u8; 4],
    pub traits: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct BushInstance {
    pub place: [f32; 4],
    pub color: [u8; 4],
    pub form: [f32; 2],
    pub traits: [u8; 4],
}

pub struct CarpetTile {
    pub tile: TileId,
    pub anchor: TileId,
    pub center: DVec3,
    pub radius_m: f64,
    pub cells: Vec<CarpetCell>,
    pub bushes: Vec<BushInstance>,
}

pub fn coverage(ground: Ground) -> f64 {
    match ground {
        Ground::Wild | Ground::Waterside => 1.0,
        Ground::Understory => 0.96,
        Ground::Garden => 0.75,
        Ground::Mangrove => 0.3,
        Ground::Sparse => 0.36,
        Ground::Bare | Ground::Water | Ground::Built | Ground::Lawn | Ground::Creeper => 0.0,
    }
}

fn tone(plant: Plant) -> u8 {
    match plant {
        Plant::SilverShrub | Plant::WhiteBush => 1,
        Plant::DarkShrub | Plant::Hibiscus => 2,
        Plant::DryShrub | Plant::DryBush | Plant::TwigShrub => 3,
        Plant::Lantana | Plant::Bougainvillea => 4,
        _ => 0,
    }
}

fn byte(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn encoded(color: [f32; 3]) -> [u8; 3] {
    color.map(|channel| byte(f64::from(channel).sqrt()))
}

fn standing(
    models: &[PlantModels],
    plant: Plant,
    variant: usize,
    found: &PlantInstance,
) -> Option<BushInstance> {
    let model = models.get(plant as usize)?.variants.get(variant)?;
    let size = plant_size(found);
    Some(BushInstance {
        place: found.place,
        color: found.color,
        form: [
            (model.radius_m * 0.82) as f32 * size,
            (model.height_m * 0.92) as f32 * size,
        ],
        traits: [tone(plant), found.traits[2], found.traits[0], 0],
    })
}

pub fn carpet(site: &Site, anchor: TileId, models: &[PlantModels]) -> Option<CarpetTile> {
    let bounds = site.tile.bounds();
    let side = CELLS + 1;
    let corners: Vec<(Ground, f64)> = (0..side * side)
        .map(|index| {
            let (column, row) = (index % side, index / side);
            let latitude = bounds.latitude(row as f64 / CELLS as f64);
            let longitude = bounds.longitude(column as f64 / CELLS as f64);
            let ground = (site.ground)(latitude, longitude);
            (ground, (site.height_m)(latitude, longitude))
        })
        .collect();
    let local = |column: f64, row: f64| {
        let latitude = bounds.latitude(row / CELLS as f64);
        let longitude = bounds.longitude(column / CELLS as f64);
        site.frame
            .from_ecef(Geodetic::new(latitude, longitude, 0.0).to_ecef())
    };
    let seed = mixed(u64::from(site.tile.x) << 32 | u64::from(site.tile.y)) ^ 21;
    let (mut lowest, mut highest) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut cells = Vec::new();
    for row in 0..CELLS {
        for column in 0..CELLS {
            let at = [
                row * side + column,
                row * side + column + 1,
                (row + 1) * side + column,
                (row + 1) * side + column + 1,
            ];
            let weights = at.map(|corner| coverage(corners[corner].0));
            if weights.iter().all(|weight| *weight <= 0.0) {
                continue;
            }
            let latitude = bounds.latitude((row as f64 + 0.5) / CELLS as f64);
            let longitude = bounds.longitude((column as f64 + 0.5) / CELLS as f64);
            let ground = (site.ground)(latitude, longitude);
            let mut dice = Dice(mixed(seed ^ (row * CELLS + column) as u64));
            let (west, south) = local(column as f64, row as f64 + 1.0).truncate().into();
            let (east, north) = local(column as f64 + 1.0, row as f64).truncate().into();
            let middle = local(column as f64 + 0.5, row as f64 + 0.5);
            let patches = Patches::at(east, north);
            let heights = at.map(|corner| corners[corner].1);
            for height in heights {
                lowest = lowest.min(height);
                highest = highest.max(height);
            }
            let is_fallen = matches!(ground, Ground::Understory | Ground::Mangrove)
                || ground == Ground::Sparse && patches.dryness > 0.45;
            let grassy = match ground {
                Ground::Wild | Ground::Waterside => 1.0,
                Ground::Sparse => 0.4,
                Ground::Garden => 0.3,
                _ => 0.0,
            };
            let [red, green, blue] = encoded((site.color)(latitude, longitude, ground));
            let (dx, dy): (f64, f64) = (east - west, north - south);
            let (west_f, south_f): (f64, f64) = (west, south);
            cells.push(CarpetCell {
                place: [west_f as f32, south_f as f32, middle.z as f32, 0.0],
                heights: heights.map(|height| height as f32),
                span: [dx as f32, dy as f32],
                color: [red, green, blue, byte(patches.dryness)],
                coverage: weights.map(byte),
                traits: [
                    byte(dice.roll()),
                    if is_fallen { FALLEN } else { LEAFY },
                    byte(grassy),
                    byte(patches.stature),
                ],
            });
        }
    }
    let mut standing_bushes = Vec::new();
    let first = (
        site.tile.x << (CHUNK_LEVELS_BELOW - CARPET_LEVELS_BELOW),
        site.tile.y << (CHUNK_LEVELS_BELOW - CARPET_LEVELS_BELOW),
    );
    let across = 1 << (CHUNK_LEVELS_BELOW - CARPET_LEVELS_BELOW);
    for south in 0..across {
        for east in 0..across {
            let tile = TileId::new(
                site.tile.level + CHUNK_LEVELS_BELOW - CARPET_LEVELS_BELOW,
                first.0 + east,
                first.1 + south,
            );
            let found = bushes(&Site { tile, ..*site });
            standing_bushes.extend(found.iter().filter_map(|(plant, variant, instance)| {
                standing(models, *plant, *variant, instance)
            }));
        }
    }
    if cells.is_empty() && standing_bushes.is_empty() {
        return None;
    }
    if !lowest.is_finite() {
        (lowest, highest) = (0.0, 0.0);
    }
    let latitude = bounds.latitude(0.5);
    let middle = (lowest + highest) / 2.0;
    let size_m = bounds.size.to_radians() * earth_core::geodesy::SEMI_MAJOR_AXIS_M;
    Some(CarpetTile {
        tile: site.tile,
        anchor,
        center: Geodetic::new(latitude, bounds.longitude(0.5), middle).to_ecef(),
        radius_m: size_m * 0.75 + (highest - lowest) / 2.0 + 3.0,
        cells,
        bushes: standing_bushes,
    })
}

impl Patches {
    pub(super) fn at(east: f64, north: f64) -> Self {
        Self {
            dryness: noise(east, north, 11.0, 1) * 0.75 + noise(east, north, 2.5, 2) * 0.25,
            stature: noise(east, north, 17.0, 3) * 0.6 + noise(east, north, 4.0, 4) * 0.4,
            thicket: noise(east, north, 7.0, 5),
            bloom: noise(east, north, 6.0, 6),
            kin: noise(east, north, 12.0, 7),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carpet_on(ground: Ground) -> Option<CarpetTile> {
        let tile = TileId::containing(14 + CARPET_LEVELS_BELOW, -8.05, -34.9);
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        carpet(
            &Site {
                tile,
                frame: &frame,
                ground: &|_, _| ground,
                is_under_tree: &|_, _| false,
                height_m: &|_, _| 5.0,
                color: &|_, _, _| [0.1, 0.2, 0.05],
                variants: &[3; 28],
            },
            tile,
            &[],
        )
    }

    #[test]
    fn green_ground_is_covered_everywhere_and_paving_and_water_never() {
        let wild = carpet_on(Ground::Wild).unwrap();
        assert_eq!(wild.cells.len(), CELLS * CELLS);
        assert!(wild.cells.iter().all(|cell| cell.coverage == [255; 4]));
        for ground in [Ground::Built, Ground::Water, Ground::Bare, Ground::Lawn] {
            assert!(carpet_on(ground).is_none());
        }
    }

    #[test]
    fn real_bare_earth_stays_mostly_bare() {
        assert!(coverage(Ground::Sparse) < 0.5);
        assert!(coverage(Ground::Wild) > 0.9);
    }
}
