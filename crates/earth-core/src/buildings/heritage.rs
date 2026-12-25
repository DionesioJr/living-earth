use std::path::Path;

use serde::Deserialize;

use super::Building;
use crate::data_file::{DataError, read_optional, region_folders};
use crate::vector_tiles::LongitudeLatitude;

const LARGEST_REPLACED_M2: f64 = 260.0;
const METRES_PER_DEGREE: f64 = 111_000.0;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Heritage {
    replaced: Vec<LongitudeLatitude>,
    zones: Vec<Vec<LongitudeLatitude>>,
}

fn contains(ring: &[LongitudeLatitude], [x, y]: LongitudeLatitude) -> bool {
    let mut inside = false;
    for (index, [ax, ay]) in ring.iter().enumerate() {
        let [bx, by] = ring[(index + 1) % ring.len()];
        if (*ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
            inside = !inside;
        }
    }
    inside
}

fn area_m2(ring: &[LongitudeLatitude]) -> f64 {
    let Some([west, south]) = ring.first().copied() else {
        return 0.0;
    };
    let east_scale = METRES_PER_DEGREE * south.to_radians().cos();
    let local: Vec<[f64; 2]> = ring
        .iter()
        .map(|[x, y]| [(x - west) * east_scale, (y - south) * METRES_PER_DEGREE])
        .collect();
    let twice: f64 = (0..local.len())
        .map(|index| {
            let [ax, ay] = local[index];
            let [bx, by] = local[(index + 1) % local.len()];
            ax * by - bx * ay
        })
        .sum();
    twice.abs() / 2.0
}

impl Heritage {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        let mut merged = Self::default();
        for folder in region_folders(regions, "city_details")? {
            let path = folder.join("heritage.json");
            if let Some(bytes) = read_optional(&path)? {
                let found: Self =
                    serde_json::from_slice(&bytes).map_err(|error| DataError::InvalidContent {
                        path,
                        detail: error.to_string(),
                    })?;
                merged.replaced.extend(found.replaced);
                merged.zones.extend(found.zones);
            }
        }
        Ok(merged)
    }

    pub fn apply(&self, buildings: &mut Vec<Building>) {
        if self.replaced.is_empty() && self.zones.is_empty() {
            return;
        }
        buildings.retain_mut(|building| {
            let Some(ring) = building.rings.first().filter(|ring| !ring.is_empty()) else {
                return true;
            };
            let count = ring.len() as f64;
            let centre = ring
                .iter()
                .fold([0.0, 0.0], |[x, y], [a, b]| [x + a / count, y + b / count]);
            building.is_historic = self.zones.iter().any(|zone| contains(zone, centre));
            let is_replaced = self.replaced.iter().any(|point| contains(ring, *point))
                && area_m2(ring) <= LARGEST_REPLACED_M2;
            !is_replaced
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(id: &str, west: f64, side: f64) -> Building {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "rings": [[[west, -8.0], [west + side, -8.0], [west + side, -8.0 + side], [west, -8.0 + side]]],
        }))
        .unwrap()
    }

    #[test]
    fn statues_replace_small_blocks_and_old_houses_are_marked() {
        let heritage = Heritage {
            replaced: vec![[-34.87995, -7.99995], [-34.8695, -7.9995]],
            zones: vec![vec![
                [-34.9, -8.1],
                [-34.875, -8.1],
                [-34.875, -7.9],
                [-34.9, -7.9],
            ]],
        };
        let mut buildings = vec![
            square("pedestal", -34.88, 0.0001),
            square("house", -34.879, 0.0001),
            square("warehouse", -34.87, 0.001),
        ];
        heritage.apply(&mut buildings);
        let kept: Vec<(&str, bool)> = buildings
            .iter()
            .map(|building| (building.id.as_str(), building.is_historic))
            .collect();
        assert_eq!(kept, [("house", true), ("warehouse", false)]);
    }
}
