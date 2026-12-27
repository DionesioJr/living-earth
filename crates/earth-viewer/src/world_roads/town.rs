use std::sync::Arc;

use earth_core::data_file::DataError;
use earth_core::geodesy::Geodetic;
use earth_core::streets::tile_frame;
use earth_core::tile::TileId;
use earth_core::vector_tiles::{LongitudeLatitude, StreetClass};
use earth_core::world_streets::{NEAR_LEVEL, WorldStreetStore, outside_of};
use glam::{DVec3, Vec3};

use super::{Bounds, DEGREE_M};
use crate::layers::world_roads::{RoadLines, RoadSegment};
use crate::renderer::Gpu;
use crate::tile_stream::TileSource;

const LEVEL: u8 = 11;
const REACHES_M: [f64; 1] = [26_000.0];
const TOLERANCE_M: f64 = 8.0;

pub struct TownRoads {
    pub store: Option<Arc<WorldStreetStore>>,
    pub regions: Bounds,
}

impl TileSource for TownRoads {
    type Block = RoadLines;

    fn reaches_m(&self) -> &'static [f64] {
        &REACHES_M
    }

    fn covers(&self, _: TileId) -> bool {
        self.store.is_some()
    }

    fn level(&self) -> u8 {
        LEVEL
    }

    fn radius_m(&self) -> f64 {
        TileId::new(LEVEL, 0, 0).bounds().size * DEGREE_M
    }

    fn bytes(block: &RoadLines) -> u64 {
        block.bytes()
    }

    fn load(
        &self,
        tile: TileId,
        _: usize,
        gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<RoadLines>, DataError> {
        let Some(store) = &self.store else {
            return Ok(None);
        };
        let center = tile_frame(tile).origin;
        let mut segments = Vec::new();
        for cell in cells_of(tile) {
            for street in outside_of(store.roads(cell)?, &self.regions) {
                let Some(rank) = rank_of(street.class).filter(|_| !street.tunnel) else {
                    continue;
                };
                let points: Vec<(Vec3, f32)> = simplified(&street.points)
                    .into_iter()
                    .map(|point| placed(point, center, ground_m))
                    .collect();
                segments.extend(points.windows(2).map(|ends| RoadSegment {
                    start: ends[0].0,
                    start_height: ends[0].1,
                    end: ends[1].0,
                    end_height: ends[1].1,
                    kind: RoadSegment::town_kind(rank),
                }));
            }
        }
        Ok(RoadLines::upload(gpu, center, &segments))
    }
}

fn cells_of(tile: TileId) -> impl Iterator<Item = TileId> {
    let shift = NEAR_LEVEL - LEVEL;
    let side = 1 << shift;
    (0..side * side).map(move |index| {
        TileId::new(
            NEAR_LEVEL,
            (tile.x << shift) + index % side,
            (tile.y << shift) + index / side,
        )
    })
}

fn placed(
    [longitude, latitude]: LongitudeLatitude,
    center: DVec3,
    ground_m: &dyn Fn(f64, f64) -> f64,
) -> (Vec3, f32) {
    let place = Geodetic::new(latitude, longitude, 0.0).to_ecef();
    (
        (place - center).as_vec3(),
        ground_m(latitude, longitude).max(0.0) as f32,
    )
}

fn rank_of(class: StreetClass) -> Option<u8> {
    Some(match class {
        StreetClass::Motorway | StreetClass::MotorwayLink => 0,
        StreetClass::Trunk | StreetClass::TrunkLink => 1,
        StreetClass::Primary | StreetClass::PrimaryLink => 2,
        StreetClass::Secondary | StreetClass::SecondaryLink => 3,
        StreetClass::Tertiary | StreetClass::TertiaryLink => 4,
        StreetClass::Unclassified
        | StreetClass::Residential
        | StreetClass::LivingStreet
        | StreetClass::Road => 5,
        _ => return None,
    })
}

fn simplified(points: &[LongitudeLatitude]) -> Vec<LongitudeLatitude> {
    let Some((first, rest)) = points.split_first() else {
        return Vec::new();
    };
    let narrow = first[1].to_radians().cos();
    let mut kept = vec![*first];
    let mut skipped: Vec<LongitudeLatitude> = Vec::new();
    for point in rest {
        let last = kept[kept.len() - 1];
        let strays = skipped
            .iter()
            .any(|middle| away_from_line_m(*middle, last, *point, narrow) > TOLERANCE_M);
        if strays && let Some(corner) = skipped.last() {
            kept.push(*corner);
            skipped.clear();
        }
        skipped.push(*point);
    }
    kept.extend(skipped.last());
    kept
}

fn away_from_line_m(
    point: LongitudeLatitude,
    start: LongitudeLatitude,
    end: LongitudeLatitude,
    narrow: f64,
) -> f64 {
    let flat = |to: LongitudeLatitude| {
        glam::DVec2::new((to[0] - start[0]) * narrow, to[1] - start[1]) * DEGREE_M
    };
    let (chord, offset) = (flat(end), flat(point));
    let share = (offset.dot(chord) / chord.length_squared().max(1e-9)).clamp(0.0, 1.0);
    offset.distance(chord * share)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_is_made_of_the_cells_inside_it() {
        let tile = TileId::containing(LEVEL, -25.43, -49.27);
        let cells: Vec<_> = cells_of(tile).collect();
        assert_eq!(cells.len(), 16);
        assert!(cells.contains(&TileId::containing(NEAR_LEVEL, -25.43, -49.27)));
    }

    #[test]
    fn simplifying_keeps_corners_and_drops_points_on_a_straight_line() {
        let straight = [[0.0, 0.0], [0.001, 0.0], [0.002, 0.0]];
        assert_eq!(simplified(&straight), [[0.0, 0.0], [0.002, 0.0]]);
        let corner = [[0.0, 0.0], [0.001, 0.0], [0.001, 0.001]];
        assert_eq!(simplified(&corner), corner);
        assert!(simplified(&[]).is_empty());
    }

    #[test]
    fn trails_are_not_drawn_from_above() {
        assert_eq!(rank_of(StreetClass::Residential), Some(5));
        assert_eq!(rank_of(StreetClass::Path), None);
        assert_eq!(rank_of(StreetClass::Service), None);
    }
}
