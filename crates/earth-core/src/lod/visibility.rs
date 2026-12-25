use glam::DVec3;

use crate::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M, SEMI_MINOR_AXIS_M, wrap_longitude};
use crate::terrain::HIGHEST_ELEVATION_M;
use crate::tile::TileId;

use super::{Elevations, LodView};

const BOUND_STEPS: usize = 4;
const BOUND_POINTS: usize = (BOUND_STEPS + 1) * (BOUND_STEPS + 1);
const FLATTENING_UNDONE: DVec3 = DVec3::new(1.0, 1.0, SEMI_MAJOR_AXIS_M / SEMI_MINOR_AXIS_M);

pub(super) struct TileShape {
    center: DVec3,
    up: DVec3,
    radius: f64,
    angular_radius: f64,
    points: [DVec3; BOUND_POINTS],
}

pub(super) struct Observer {
    position: DVec3,
    geodetic: Geodetic,
}

impl Observer {
    pub(super) fn new(position: DVec3) -> Self {
        Self {
            position,
            geodetic: Geodetic::from_ecef(position),
        }
    }

    pub(super) fn distance(&self, view: &LodView, tile: TileId, shape: &TileShape) -> f64 {
        let bounds = tile.bounds();
        let half = bounds.size / 2.0;
        let center_longitude = bounds.longitude(0.5);
        let from_center = wrap_longitude(self.geodetic.longitude_deg - center_longitude);
        let nearest = Geodetic::new(
            self.geodetic
                .latitude_deg
                .clamp(bounds.south(), bounds.north),
            center_longitude + from_center.clamp(-half, half),
            view.ground_height_m * view.exaggeration,
        )
        .to_ecef();
        shape
            .points
            .iter()
            .map(|point| point.distance_squared(self.position))
            .fold(nearest.distance_squared(self.position), f64::min)
            .sqrt()
            .max(1.0)
    }
}

impl TileShape {
    pub(super) fn new(tile: TileId) -> Self {
        let bounds = tile.bounds();
        let geodetic = |column: f64, row: f64| {
            Geodetic::new(bounds.latitude(row), bounds.longitude(column), 0.0)
        };
        let center = geodetic(0.5, 0.5);
        let up = center.up();
        let center = center.to_ecef();
        let steps = BOUND_STEPS + 1;
        let points: [DVec3; BOUND_POINTS] = std::array::from_fn(|index| {
            geodetic(
                (index % steps) as f64 / BOUND_STEPS as f64,
                (index / steps) as f64 / BOUND_STEPS as f64,
            )
            .to_ecef()
        });
        let widest = |measure: &dyn Fn(DVec3) -> f64| {
            points
                .iter()
                .map(|point| measure(*point))
                .fold(0.0, f64::max)
                * 1.05
        };
        Self {
            center,
            up,
            radius: widest(&|point| point.distance(center)),
            angular_radius: widest(&|point| point.angle_between(center)),
            points,
        }
    }

    pub(super) fn is_in_sight(&self, view: &LodView, elevations: Elevations) -> bool {
        let middle = (elevations.highest_m + elevations.lowest_m) / 2.0 * view.exaggeration;
        let relief = (elevations.highest_m - elevations.lowest_m) / 2.0 * view.exaggeration;
        let radius = self.radius * (1.0 + middle.abs() / SEMI_MINOR_AXIS_M) + relief;
        let offset = self.center + self.up * middle - view.eye;
        view.frustum_normals
            .iter()
            .all(|normal| normal.dot(offset) >= -radius)
            && self.is_above_horizon(view, elevations)
    }

    pub(super) fn is_above_horizon(&self, view: &LodView, elevations: Elevations) -> bool {
        let eye = view.eye * FLATTENING_UNDONE;
        let occluder = SEMI_MAJOR_AXIS_M + view.occluder_height_m * view.exaggeration;
        let highest = elevations.highest_m.clamp(0.0, HIGHEST_ELEVATION_M);
        let highest = SEMI_MAJOR_AXIS_M + highest * view.exaggeration * FLATTENING_UNDONE.z;
        let horizon = (occluder / eye.length().max(occluder)).acos() + (occluder / highest).acos();
        eye.angle_between(self.center * FLATTENING_UNDONE) <= self.angular_radius + horizon
    }
}
