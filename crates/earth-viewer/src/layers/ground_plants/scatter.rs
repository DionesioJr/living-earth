use bytemuck::{Pod, Zeroable};
use earth_core::geodesy::{EnuFrame, Geodetic, SEMI_MAJOR_AXIS_M};
use earth_core::tile::{TileBounds, TileId};
use earth_core::vegetation::Ground;
use glam::DVec3;

use super::choice::{Choice, Dice, Patches, cover, fallen, herbaceous, lawn, mixed, woody};
use super::species::{PLANTS, Plant};

pub const CHUNK_LEVELS_BELOW: u8 = 7;
const GRASS_SPACING_M: f64 = 0.33;
const LAWN_SPACING_M: f64 = 0.36;
const COVER_SPACING_M: f64 = 0.4;
const LITTER_SPACING_M: f64 = 0.7;
const SHRUB_SPACING_M: f64 = 1.5;
pub(super) const OPEN_SHADE: u8 = 255;
pub(super) const SHADED: u8 = 150;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct PlantInstance {
    pub place: [f32; 4],
    pub color: [u8; 4],
    pub traits: [u8; 4],
}

pub struct Batch {
    pub plant: Plant,
    pub variant: usize,
    pub instances: Vec<PlantInstance>,
}

pub struct Chunk {
    pub center: DVec3,
    pub radius_m: f64,
    pub batches: Vec<Batch>,
}

pub struct Site<'a> {
    pub tile: TileId,
    pub frame: &'a EnuFrame,
    pub ground: &'a dyn Fn(f64, f64) -> Ground,
    pub is_under_tree: &'a dyn Fn(f64, f64) -> bool,
    pub height_m: &'a dyn Fn(f64, f64) -> f64,
    pub color: &'a dyn Fn(f64, f64, Ground) -> [f32; 3],
    pub variants: &'a [usize],
}

struct Scatter<'a, 'b> {
    site: &'a Site<'b>,
    bounds: TileBounds,
    metres: [f64; 2],
    origin_m: [f64; 2],
    batches: Vec<Batch>,
    lowest: f64,
    highest: f64,
}

impl Scatter<'_, '_> {
    fn layer(
        &mut self,
        spacing_m: f64,
        salt: u64,
        only_under_trees: bool,
        choose: impl Fn(Ground, &Patches, &mut Dice) -> Option<Choice>,
    ) {
        let [width, height] = self.metres;
        let columns = (width / spacing_m).round().max(1.0) as usize;
        let rows = (height / spacing_m).round().max(1.0) as usize;
        let seed = mixed(u64::from(self.site.tile.x) << 32 | u64::from(self.site.tile.y)) ^ salt;
        for row in 0..rows {
            for column in 0..columns {
                let mut dice = Dice(mixed(seed ^ (row * columns + column) as u64));
                let across = (column as f64 + dice.roll()) / columns as f64;
                let down = (row as f64 + dice.roll()) / rows as f64;
                let latitude = self.bounds.latitude(down);
                let longitude = self.bounds.longitude(across);
                let ground = (self.site.ground)(latitude, longitude);
                if only_under_trees && !(self.site.is_under_tree)(latitude, longitude)
                    || matches!(ground, Ground::Bare | Ground::Water | Ground::Built)
                {
                    continue;
                }
                let east = self.origin_m[0] + across * width;
                let north = self.origin_m[1] - down * height;
                let patches = Patches::at(east, north);
                let Some(chosen) = choose(ground, &patches, &mut dice) else {
                    continue;
                };
                let is_shaded = (self.site.is_under_tree)(latitude, longitude);
                let chosen = Choice {
                    shade: if is_shaded {
                        chosen.shade.min(SHADED)
                    } else {
                        chosen.shade
                    },
                    ..chosen
                };
                self.add(chosen, latitude, longitude, ground, &mut dice);
            }
        }
    }

    fn add(
        &mut self,
        chosen: Choice,
        latitude: f64,
        longitude: f64,
        ground: Ground,
        dice: &mut Dice,
    ) {
        let index = chosen.plant as usize;
        let variants = self.site.variants[index].max(1);
        let variant = (dice.roll() * variants as f64) as usize % variants;
        let on_ellipsoid = Geodetic::new(latitude, longitude, 0.0).to_ecef();
        let local = self.site.frame.from_ecef(on_ellipsoid);
        let height = (self.site.height_m)(latitude, longitude);
        self.lowest = self.lowest.min(height);
        self.highest = self.highest.max(height);
        let color = (self.site.color)(latitude, longitude, ground)
            .map(|channel| (channel.clamp(0.0, 1.0).sqrt() * 255.0).round() as u8);
        let byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        let slot = self
            .batches
            .iter()
            .position(|batch| batch.plant == chosen.plant && batch.variant == variant);
        let slot = slot.unwrap_or_else(|| {
            self.batches.push(Batch {
                plant: chosen.plant,
                variant,
                instances: Vec::new(),
            });
            self.batches.len() - 1
        });
        self.batches[slot].instances.push(PlantInstance {
            place: [
                local.x as f32,
                local.y as f32,
                local.z as f32,
                height as f32,
            ],
            color: [color[0], color[1], color[2], chosen.shade],
            traits: [
                byte(dice.roll()),
                byte((chosen.size - 0.25) / 1.75),
                byte(dice.roll()),
                chosen.plant.group(),
            ],
        });
    }
}

impl<'a, 'b> Scatter<'a, 'b> {
    fn over(site: &'a Site<'b>) -> Self {
        let bounds = site.tile.bounds();
        let latitude = bounds.latitude(0.5);
        let degree = SEMI_MAJOR_AXIS_M.to_radians();
        Self {
            site,
            bounds,
            metres: [
                bounds.size * degree * latitude.to_radians().cos(),
                bounds.size * degree,
            ],
            origin_m: [
                bounds.west * degree * latitude.to_radians().cos(),
                bounds.north * degree,
            ],
            batches: Vec::new(),
            lowest: f64::INFINITY,
            highest: f64::NEG_INFINITY,
        }
    }
}

pub fn plant_size(instance: &PlantInstance) -> f32 {
    0.25 + f32::from(instance.traits[1]) / 255.0 * 1.75
}

pub fn bushes(site: &Site) -> Vec<(Plant, usize, PlantInstance)> {
    let mut scattered = Scatter::over(site);
    scattered.layer(SHRUB_SPACING_M, 13, false, woody);
    scattered
        .batches
        .iter()
        .filter(|batch| batch.plant.group() == Plant::Shrub.group())
        .flat_map(|batch| {
            batch
                .instances
                .iter()
                .map(|instance| (batch.plant, batch.variant, *instance))
        })
        .collect()
}

pub fn scatter(site: &Site) -> Option<Chunk> {
    let mut scattered = Scatter::over(site);
    scattered.layer(GRASS_SPACING_M, 11, false, herbaceous);
    scattered.layer(LAWN_SPACING_M, 12, false, |ground, _, dice| {
        lawn(ground, dice)
    });
    scattered.layer(SHRUB_SPACING_M, 13, false, woody);
    scattered.layer(COVER_SPACING_M, 14, false, |ground, _, dice| {
        cover(ground, dice)
    });
    scattered.layer(LITTER_SPACING_M, 15, true, |ground, _, dice| {
        fallen(ground, dice)
    });
    if scattered.batches.is_empty() {
        return None;
    }
    for batch in &mut scattered.batches {
        batch.instances.sort_by_key(|instance| instance.traits[2]);
    }
    let middle = (scattered.lowest + scattered.highest) / 2.0;
    let bounds = scattered.bounds;
    let [width, height] = scattered.metres;
    Some(Chunk {
        center: Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), middle).to_ecef(),
        radius_m: width.hypot(height) / 2.0 + (scattered.highest - scattered.lowest) / 2.0 + 3.0,
        batches: scattered.batches,
    })
}

pub fn chunk_variants(counts: &[usize]) -> Vec<usize> {
    PLANTS
        .iter()
        .map(|plant| counts.get(*plant as usize).copied().unwrap_or(1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk_on(ground: Ground) -> Option<Chunk> {
        let tile = TileId::containing(14 + CHUNK_LEVELS_BELOW, -8.05, -34.9);
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        scatter(&Site {
            tile,
            frame: &frame,
            ground: &|_, _| ground,
            is_under_tree: &|_, _| false,
            height_m: &|_, _| 5.0,
            color: &|_, _, _| [0.1, 0.2, 0.05],
            variants: &[3; 28],
        })
    }

    fn plants(ground: Ground) -> Vec<(Plant, usize)> {
        chunk_on(ground).map_or_else(Vec::new, |chunk| {
            chunk
                .batches
                .iter()
                .map(|batch| (batch.plant, batch.instances.len()))
                .collect()
        })
    }

    #[test]
    fn nothing_grows_on_paving_water_or_bare_ground() {
        for ground in [Ground::Bare, Ground::Water, Ground::Built] {
            assert!(chunk_on(ground).is_none());
        }
    }

    #[test]
    fn wild_ground_is_dense_and_lawns_are_only_mown_grass() {
        let wild: usize = plants(Ground::Wild).iter().map(|(_, count)| count).sum();
        assert!(wild > 300, "{wild}");
        assert!(
            plants(Ground::Lawn)
                .iter()
                .all(|(plant, _)| *plant == Plant::Lawn)
        );
    }

    #[test]
    fn the_same_chunk_is_always_planted_alike_and_in_rank_order() {
        let (first, second) = (
            chunk_on(Ground::Wild).unwrap(),
            chunk_on(Ground::Wild).unwrap(),
        );
        for (a, b) in first.batches.iter().zip(&second.batches) {
            assert_eq!(a.instances.len(), b.instances.len());
            assert!(a.instances.is_sorted_by_key(|instance| instance.traits[2]));
        }
    }
}
