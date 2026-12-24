use glam::DVec3;

use crate::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M, SEMI_MINOR_AXIS_M, wrap_longitude};
use crate::mesh::GridStride;
use crate::terrain::{HIGHEST_ELEVATION_M, LOWEST_ELEVATION_M};
use crate::tile::{TILE_CELLS, TileId};

const MAX_CELL_PIXELS: f64 = 1.5;
const NARROWEST_PARALLEL: f64 = 0.1;
const BOUND_STEPS: usize = 4;

pub struct LodView {
    pub eye: DVec3,
    pub frustum_normals: [DVec3; 5],
    pub pixels_per_radian: f64,
    pub exaggeration: f64,
    pub ground_height_m: f64,
}

#[derive(Debug, Default)]
pub struct Selection {
    pub draw: Vec<DrawTile>,
    pub missing: Vec<TileId>,
    pub visited: Vec<TileId>,
}

#[derive(Clone, Copy, Debug)]
pub struct DrawTile {
    pub id: TileId,
    pub stride: GridStride,
}

struct TileQueries<L, R> {
    is_loaded: L,
    can_refine: R,
}

struct TileShape {
    center: DVec3,
    points: [DVec3; (BOUND_STEPS + 1) * (BOUND_STEPS + 1)],
}

pub fn select(
    view: &LodView,
    is_loaded: impl Fn(TileId) -> bool,
    can_refine: impl Fn(TileId) -> bool,
) -> Selection {
    let tiles = TileQueries {
        is_loaded,
        can_refine,
    };
    let mut selection = Selection::default();
    let mut missing = Vec::new();
    for root in TileId::ROOTS {
        if (tiles.is_loaded)(root) {
            visit(view, &tiles, root, &mut selection, &mut missing);
        } else {
            missing.push((f64::INFINITY, root));
        }
    }
    missing.sort_by(|a, b| b.0.total_cmp(&a.0));
    selection.missing = missing.into_iter().map(|(_, tile)| tile).collect();
    selection
}

fn visit(
    view: &LodView,
    tiles: &TileQueries<impl Fn(TileId) -> bool, impl Fn(TileId) -> bool>,
    tile: TileId,
    selection: &mut Selection,
    missing: &mut Vec<(f64, TileId)>,
) {
    selection.visited.push(tile);
    let shape = TileShape::new(tile);
    if !is_visible(view, &shape) {
        return;
    }
    let is_loaded = &tiles.is_loaded;
    let pixels = cell_pixels(view, tile, &shape);
    let drawn = DrawTile {
        id: tile,
        stride: GridStride::for_cell(tile, pixels),
    };
    if !(tiles.can_refine)(tile) || pixels * polar_compensation(tile) <= MAX_CELL_PIXELS {
        selection.draw.push(drawn);
        return;
    }
    let children: Vec<TileId> = tile
        .children()
        .into_iter()
        .filter(|child| is_visible(view, &TileShape::new(*child)))
        .collect();
    let before = missing.len();
    missing.extend(
        children
            .iter()
            .filter(|child| !is_loaded(**child))
            .map(|child| (pixels, *child)),
    );
    if missing.len() > before {
        selection.draw.push(drawn);
        selection
            .visited
            .extend(children.into_iter().filter(|child| is_loaded(*child)));
        return;
    }
    for child in children {
        visit(view, tiles, child, selection, missing);
    }
}

impl TileShape {
    fn new(tile: TileId) -> Self {
        let bounds = tile.bounds();
        let point = |column: f64, row: f64| {
            Geodetic::new(bounds.latitude(row), bounds.longitude(column), 0.0).to_ecef()
        };
        let steps = BOUND_STEPS + 1;
        Self {
            center: point(0.5, 0.5),
            points: std::array::from_fn(|index| {
                point(
                    (index % steps) as f64 / BOUND_STEPS as f64,
                    (index / steps) as f64 / BOUND_STEPS as f64,
                )
            }),
        }
    }
}

fn is_visible(view: &LodView, shape: &TileShape) -> bool {
    let relief = view.exaggeration * HIGHEST_ELEVATION_M.max(-LOWEST_ELEVATION_M);
    let radius = shape
        .points
        .iter()
        .map(|point| point.distance(shape.center))
        .fold(0.0, f64::max)
        * 1.05
        + relief;
    let offset = shape.center - view.eye;
    if view
        .frustum_normals
        .iter()
        .any(|normal| normal.dot(offset) < -radius)
    {
        return false;
    }

    let occluder = SEMI_MINOR_AXIS_M + LOWEST_ELEVATION_M * view.exaggeration;
    let highest = SEMI_MAJOR_AXIS_M + HIGHEST_ELEVATION_M * view.exaggeration;
    let angular_radius = shape
        .points
        .iter()
        .map(|point| point.angle_between(shape.center))
        .fold(0.0, f64::max)
        * 1.05;
    let horizon = (occluder / view.eye.length().max(occluder)).acos() + (occluder / highest).acos();
    view.eye.angle_between(shape.center) <= angular_radius + horizon
}

fn cell_pixels(view: &LodView, tile: TileId, shape: &TileShape) -> f64 {
    let bounds = tile.bounds();
    let eye = Geodetic::from_ecef(view.eye);
    let half = bounds.size / 2.0;
    let center_longitude = bounds.longitude(0.5);
    let nearest = Geodetic::new(
        eye.latitude_deg.clamp(bounds.south(), bounds.north),
        center_longitude + wrap_longitude(eye.longitude_deg - center_longitude).clamp(-half, half),
        view.ground_height_m * view.exaggeration,
    )
    .to_ecef();
    let distance = shape
        .points
        .iter()
        .map(|point| point.distance(view.eye))
        .fold(nearest.distance(view.eye), f64::min)
        .max(1.0);
    let cell_m = (bounds.size / TILE_CELLS as f64).to_radians() * SEMI_MAJOR_AXIS_M;
    cell_m / distance * view.pixels_per_radian
}

fn polar_compensation(tile: TileId) -> f64 {
    tile.bounds()
        .widest_parallel()
        .max(NARROWEST_PARALLEL)
        .sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looking_down(latitude: f64, longitude: f64, height: f64) -> LodView {
        let position = Geodetic::new(latitude, longitude, height);
        let frame = position.enu_frame();
        let down = -frame.up;
        let half_angle = 25.0_f64.to_radians();
        let side = |axis: DVec3| down * half_angle.sin() + axis * half_angle.cos();
        LodView {
            eye: frame.origin,
            frustum_normals: [
                side(frame.east),
                side(-frame.east),
                side(frame.north),
                side(-frame.north),
                down,
            ],
            pixels_per_radian: 1000.0,
            exaggeration: 1.0,
            ground_height_m: 0.0,
        }
    }

    fn contains(tile: &TileId, latitude: f64, longitude: f64) -> bool {
        TileId::containing(tile.level, latitude, longitude) == *tile
    }

    #[test]
    fn requests_roots_before_anything_else() {
        let selection = select(&looking_down(0.0, 0.0, 1.0e6), |_| false, |_| true);
        assert!(selection.draw.is_empty());
        assert_eq!(selection.missing.len(), 2);
    }

    #[test]
    fn detail_grows_as_the_camera_descends() {
        let mut previous = 0;
        for height in [5.0e8, 2.0e7, 3.0e6, 5.0e5, 2.0e4] {
            for (lat, lon) in [(-8.05, -34.9), (89.9, 10.0), (0.0, 179.99)] {
                let selection = select(&looking_down(lat, lon, height), |_| true, |t| t.level < 7);
                assert!(selection.missing.is_empty());
                assert_eq!(
                    selection
                        .draw
                        .iter()
                        .filter(|t| contains(&t.id, lat, lon))
                        .count(),
                    1
                );
                let limit = if lat > 85.0 { 260 } else { 60 };
                assert!(
                    selection.draw.len() < limit,
                    "{lat} {height}: {}",
                    selection.draw.len()
                );
            }
            let selection = select(
                &looking_down(-8.05, -34.9, height),
                |_| true,
                |t| t.level < 7,
            );
            let level = selection.draw.iter().map(|t| t.id.level).max().unwrap();
            assert!(level >= previous);
            previous = level;
        }
        assert_eq!(previous, 7);
    }

    #[test]
    fn keeps_parent_until_children_arrive() {
        let selection = select(
            &looking_down(10.0, 20.0, 1.0e5),
            |tile| tile.level == 0,
            |_| true,
        );
        assert!(selection.draw.iter().all(|tile| tile.id.level == 0));
        assert!(selection.missing.iter().all(|tile| tile.level == 1));
        assert!(!selection.missing.is_empty());
    }

    #[test]
    fn far_side_of_the_planet_is_culled() {
        let selection = select(&looking_down(0.0, 0.0, 1.0e7), |_| true, |t| t.level < 7);
        assert!(
            !selection
                .draw
                .iter()
                .any(|t| t.id.level > 0 && contains(&t.id, 0.0, 179.0))
        );
    }
}
