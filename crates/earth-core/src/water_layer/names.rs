use std::collections::HashMap;

use super::area::Area;
use super::{MAIN_WORLD_RANK, WaterAtlas};
use crate::tile::TileId;
use crate::vector_tiles::LongitudeLatitude;

#[derive(Clone, Debug, PartialEq)]
pub struct WaterName {
    pub name: String,
    pub point: LongitudeLatitude,
    pub rank: u32,
    pub length_m: f64,
    pub is_regional: bool,
}

const METRES_PER_DEGREE: f64 = 111_000.0;
const WORLD_NAME_LEVEL: u8 = 3;
const REGION_NAME_CELL_DEGREES: f64 = 0.03;
const WORLD_NAME_CELL_DEGREES: f64 = 8.0;
const SHORTEST_NAMED_M: f64 = 400.0;
const NEARBY_AREA_RANK: u32 = 8;

fn length_m(points: &[LongitudeLatitude]) -> f64 {
    points
        .windows(2)
        .map(|pair| {
            let shrink = pair[0][1].to_radians().cos();
            ((pair[1][0] - pair[0][0]) * shrink).hypot(pair[1][1] - pair[0][1]) * METRES_PER_DEGREE
        })
        .sum()
}

impl WaterAtlas {
    pub fn name_cell(&self, latitude: f64, longitude: f64) -> Option<(u32, u32)> {
        let level = self.tiled.first()?.level;
        let cell = TileId::containing(level, latitude, longitude);
        Some((cell.x, cell.y))
    }

    pub fn names_around(&self, (x, y): (u32, u32)) -> Vec<WaterName> {
        let mut found: HashMap<String, WaterName> = HashMap::new();
        for layer in &self.tiled {
            let centre = TileId::new(layer.level, x, y);
            let around = (-1..=1).flat_map(|south| (-1..=1).map(move |east| (east, south)));
            for tile in around.filter_map(|(east, south)| centre.neighbor(east, south)) {
                let Ok(features) = self.tile_features(layer, tile) else {
                    continue;
                };
                let lines = features.content.rivers.iter().filter_map(|river| {
                    let middle = *river.points.get(river.points.len() / 2)?;
                    let length = length_m(&river.points);
                    Some((river.name.as_ref()?, middle, river.rank, length))
                });
                let areas = features.content.areas.iter().filter_map(|area| {
                    let ring = area.rings.first()?;
                    let bounds = Area::of(ring);
                    let centre = [
                        (bounds.west + bounds.east) / 2.0,
                        (bounds.south + bounds.north) / 2.0,
                    ];
                    let rank = NEARBY_AREA_RANK;
                    Some((area.name.as_ref()?, centre, rank, length_m(ring) / 2.0))
                });
                for (name, point, rank, length_m) in lines.chain(areas) {
                    if self.has_region_at(point) {
                        continue;
                    }
                    let entry = found.entry(name.clone()).or_insert_with(|| WaterName {
                        name: name.clone(),
                        point,
                        rank,
                        length_m: 0.0,
                        is_regional: false,
                    });
                    if length_m > entry.length_m {
                        (entry.point, entry.length_m) = (point, length_m);
                    }
                }
            }
        }
        found.into_values().collect()
    }

    fn has_region_at(&self, [longitude, latitude]: LongitudeLatitude) -> bool {
        self.layers.iter().any(|layer| {
            layer
                .bounds
                .is_some_and(|area| area.contains(latitude, longitude))
        })
    }

    pub fn names(&self) -> Vec<WaterName> {
        let mut found: HashMap<(String, i64, i64), WaterName> = HashMap::new();
        for layer in &self.layers {
            let is_regional = layer.bounds.is_some();
            if !is_regional && layer.level != WORLD_NAME_LEVEL {
                continue;
            }
            let Ok(features) = self.features(layer) else {
                continue;
            };
            let lines = features
                .content
                .rivers
                .iter()
                .filter(|river| !is_regional || river.class == "river")
                .filter_map(|river| {
                    let middle = *river.points.get(river.points.len() / 2)?;
                    Some((
                        river.name.as_ref()?,
                        middle,
                        river.rank,
                        length_m(&river.points),
                    ))
                });
            let areas = features.content.areas.iter().filter_map(|area| {
                let ring = area.rings.first()?;
                let bounds = Area::of(ring);
                let centre = [
                    (bounds.west + bounds.east) / 2.0,
                    (bounds.south + bounds.north) / 2.0,
                ];
                let rank = u32::from(!is_regional) * MAIN_WORLD_RANK;
                Some((area.name.as_ref()?, centre, rank, length_m(ring) / 2.0))
            });
            let cell = if is_regional {
                REGION_NAME_CELL_DEGREES
            } else {
                WORLD_NAME_CELL_DEGREES
            };
            for (name, point, rank, length_m) in lines.chain(areas) {
                if is_regional && length_m < SHORTEST_NAMED_M {
                    continue;
                }
                let key = (
                    name.clone(),
                    (point[0] / cell).floor() as i64,
                    (point[1] / cell).floor() as i64,
                );
                let entry = found.entry(key).or_insert_with(|| WaterName {
                    name: name.clone(),
                    point,
                    rank,
                    length_m: 0.0,
                    is_regional,
                });
                if length_m > entry.length_m {
                    (entry.point, entry.length_m) = (point, length_m);
                }
            }
        }
        let mut names: Vec<WaterName> = found.into_values().collect();
        names.sort_by(|a, b| {
            a.rank
                .cmp(&b.rank)
                .then_with(|| b.length_m.total_cmp(&a.length_m))
                .then_with(|| a.name.cmp(&b.name))
        });
        names
    }
}
