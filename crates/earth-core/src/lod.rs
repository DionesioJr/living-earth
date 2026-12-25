use std::borrow::Borrow;
use std::collections::HashSet;

use glam::DVec3;

use crate::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M, SEMI_MINOR_AXIS_M, wrap_longitude};
use crate::mesh::GridStride;
use crate::terrain::{HIGHEST_ELEVATION_M, Heightfield};
use crate::tile::{TILE_CELLS, TileId};

const MAX_CELL_PIXELS: f64 = 1.5;
const MAX_TYPICAL_ERROR_PIXELS: f64 = 0.35;
const MAX_PEAK_ERROR_PIXELS: f64 = 2.0;
const MAX_SEA_ERROR_PIXELS: f64 = 0.1;
const NARROWEST_PARALLEL: f64 = 0.1;
const BOUND_STEPS: usize = 4;
const BOUND_POINTS: usize = (BOUND_STEPS + 1) * (BOUND_STEPS + 1);
const UNKNOWN_RELIEF_M: f64 = 500.0;
const FLATTENING_UNDONE: DVec3 = DVec3::new(1.0, 1.0, SEMI_MAJOR_AXIS_M / SEMI_MINOR_AXIS_M);
const HIGHEST_TIDE_M: f64 = 2.0;

pub struct LodView {
    pub eye: DVec3,
    pub ahead: DVec3,
    pub frustum_normals: [DVec3; 5],
    pub pixels_per_radian: f64,
    pub exaggeration: f64,
    pub ground_height_m: f64,
    pub occluder_height_m: f64,
    pub capacity: usize,
}

#[derive(Debug, Default)]
pub struct Selection {
    pub draw: Vec<DrawTile>,
    pub missing: Vec<TileId>,
    pub kept: Vec<TileId>,
}

#[derive(Clone, Copy, Debug)]
pub struct DrawTile {
    pub id: TileId,
    pub stride: GridStride,
    pub sea_stride: GridStride,
    pub tolerance_m: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Elevations {
    pub lowest_m: f64,
    pub highest_m: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct DetailStep {
    pub stride: GridStride,
    pub typical_error_m: f64,
    pub peak_error_m: f64,
    pub curve_error_m: f64,
}

pub struct TileDetail {
    pub elevations: Elevations,
    pub steps: Vec<DetailStep>,
    shape: TileShape,
    children: [TileShape; 4],
}

struct TileShape {
    center: DVec3,
    up: DVec3,
    radius: f64,
    angular_radius: f64,
    points: [DVec3; BOUND_POINTS],
}

struct Observer {
    position: DVec3,
    geodetic: Geodetic,
}

struct Tiles<L, R> {
    detail: L,
    can_refine: R,
}

pub fn select<D: Borrow<TileDetail>>(
    view: &LodView,
    detail: impl Fn(TileId) -> Option<D>,
    can_refine: impl Fn(TileId) -> bool,
) -> Selection {
    let tiles = Tiles { detail, can_refine };
    let mut selection = Selection::default();
    let mut missing = Vec::new();
    let mut surroundings = Vec::new();
    let eye = Observer::new(view.eye);
    let path = if view.ahead.distance(view.eye) > 1.0 {
        vec![
            Observer::new(view.eye.lerp(view.ahead, 0.5)),
            Observer::new(view.ahead),
        ]
    } else {
        Vec::new()
    };
    for root in TileId::ROOTS {
        match (tiles.detail)(root) {
            Some(detail) => {
                let detail = detail.borrow();
                visit(
                    view,
                    &eye,
                    &tiles,
                    root,
                    detail,
                    &mut selection,
                    &mut missing,
                );
                surround(view, &eye, &path, &tiles, root, detail, &mut surroundings);
            }
            None => missing.push((f64::INFINITY, root)),
        }
    }
    let by_importance = |a: &(f64, TileId), b: &(f64, TileId)| b.0.total_cmp(&a.0);
    missing.sort_by(by_importance);
    surroundings.sort_by(by_importance);
    selection.missing = missing.into_iter().map(|(_, tile)| tile).collect();

    let mut chosen: HashSet<TileId> = selection
        .kept
        .iter()
        .chain(&selection.missing)
        .copied()
        .collect();
    for (_, tile) in surroundings {
        if chosen.len() >= view.capacity {
            break;
        }
        if chosen.insert(tile) {
            if (tiles.detail)(tile).is_some() {
                selection.kept.push(tile);
            } else {
                selection.missing.push(tile);
            }
        }
    }
    selection
}

fn visit<D: Borrow<TileDetail>>(
    view: &LodView,
    eye: &Observer,
    tiles: &Tiles<impl Fn(TileId) -> Option<D>, impl Fn(TileId) -> bool>,
    tile: TileId,
    detail: &TileDetail,
    selection: &mut Selection,
    missing: &mut Vec<(f64, TileId)>,
) {
    selection.kept.push(tile);
    let distance = eye.distance(view, tile, &detail.shape);
    let pixel_m = distance / view.pixels_per_radian;
    let drawn = DrawTile {
        id: tile,
        stride: detail.coarsest(|step| {
            let typical_m = step.typical_error_m * view.exaggeration + step.curve_error_m;
            let peak_m = step.peak_error_m * view.exaggeration + step.curve_error_m;
            typical_m <= MAX_TYPICAL_ERROR_PIXELS * pixel_m
                && peak_m <= MAX_PEAK_ERROR_PIXELS * pixel_m
        }),
        sea_stride: detail.coarsest(|step| step.curve_error_m <= MAX_SEA_ERROR_PIXELS * pixel_m),
        tolerance_m: MAX_PEAK_ERROR_PIXELS * pixel_m,
    };
    let pixels = cell_pixels(view, tile, distance);
    if !(tiles.can_refine)(tile) || pixels * polar_compensation(tile) <= MAX_CELL_PIXELS {
        if detail.shape.is_in_sight(view, detail.elevations) {
            selection.draw.push(drawn);
        }
        return;
    }
    let children: Vec<(TileId, Option<D>, bool)> = tile
        .children()
        .into_iter()
        .zip(&detail.children)
        .map(|(child, shape)| {
            let loaded = (tiles.detail)(child);
            let elevations = loaded.as_ref().map_or_else(
                || detail.elevations.widened(),
                |loaded| loaded.borrow().elevations,
            );
            let is_in_sight = shape.is_in_sight(view, elevations);
            (child, loaded, is_in_sight)
        })
        .collect();
    if !children.iter().any(|(_, _, is_in_sight)| *is_in_sight) {
        return;
    }
    if children.iter().any(|(_, loaded, _)| loaded.is_none()) {
        selection.draw.push(drawn);
        for (child, loaded, _) in children {
            match loaded {
                Some(_) => selection.kept.push(child),
                None => missing.push((pixels, child)),
            }
        }
        return;
    }
    for (child, loaded, is_in_sight) in children {
        match loaded {
            Some(loaded) if is_in_sight => {
                visit(view, eye, tiles, child, loaded.borrow(), selection, missing);
            }
            _ => selection.kept.push(child),
        }
    }
}

fn surround<D: Borrow<TileDetail>>(
    view: &LodView,
    eye: &Observer,
    path: &[Observer],
    tiles: &Tiles<impl Fn(TileId) -> Option<D>, impl Fn(TileId) -> bool>,
    tile: TileId,
    detail: &TileDetail,
    found: &mut Vec<(f64, TileId)>,
) {
    let distance = path
        .iter()
        .map(|observer| observer.distance(view, tile, &detail.shape))
        .fold(eye.distance(view, tile, &detail.shape), f64::min);
    let pixels = cell_pixels(view, tile, distance) * polar_compensation(tile);
    found.push((pixels, tile));
    if !(tiles.can_refine)(tile) || pixels <= MAX_CELL_PIXELS {
        return;
    }
    for (child, shape) in tile.children().into_iter().zip(&detail.children) {
        if !shape.is_above_horizon(view, detail.elevations.widened()) {
            continue;
        }
        match (tiles.detail)(child) {
            Some(loaded) => surround(view, eye, path, tiles, child, loaded.borrow(), found),
            None => {
                let distance = path
                    .iter()
                    .map(|observer| observer.distance(view, child, shape))
                    .fold(eye.distance(view, child, shape), f64::min);
                let pixels = cell_pixels(view, child, distance) * polar_compensation(child);
                found.push((pixels, child));
            }
        }
    }
}

impl TileDetail {
    pub fn new(tile: TileId, field: &Heightfield) -> Self {
        let (lowest, highest) = field.range();
        let highest = if lowest < 0.0 {
            f64::from(highest).max(HIGHEST_TIDE_M)
        } else {
            f64::from(highest)
        };
        let cell = (tile.bounds().size / TILE_CELLS as f64).to_radians();
        let sagitta = |cells: usize, shrink: f64| {
            (cell * cells as f64 * shrink).powi(2) * SEMI_MAJOR_AXIS_M / 8.0
        };
        let (mut typical_error_m, mut peak_error_m) = (0.0_f64, 0.0_f64);
        let steps = GridStride::choices(tile)
            .into_iter()
            .map(|stride| {
                let (typical, peak) = field.simplification_error(stride.columns, stride.rows);
                typical_error_m = typical_error_m.max(typical);
                peak_error_m = peak_error_m.max(peak);
                DetailStep {
                    stride,
                    typical_error_m,
                    peak_error_m,
                    curve_error_m: sagitta(stride.rows, 1.0)
                        + sagitta(stride.columns, tile.bounds().widest_parallel()),
                }
            })
            .collect();
        Self {
            elevations: Elevations {
                lowest_m: f64::from(lowest),
                highest_m: highest,
            },
            steps,
            shape: TileShape::new(tile),
            children: tile.children().map(TileShape::new),
        }
    }

    fn coarsest(&self, is_accurate: impl Fn(&DetailStep) -> bool) -> GridStride {
        self.steps
            .iter()
            .rev()
            .find(|step| is_accurate(step))
            .map_or(GridStride::FULL, |step| step.stride)
    }
}

impl Elevations {
    fn widened(self) -> Self {
        Self {
            lowest_m: self.lowest_m - UNKNOWN_RELIEF_M,
            highest_m: self.highest_m + UNKNOWN_RELIEF_M,
        }
    }
}

impl Observer {
    fn new(position: DVec3) -> Self {
        Self {
            position,
            geodetic: Geodetic::from_ecef(position),
        }
    }

    fn distance(&self, view: &LodView, tile: TileId, shape: &TileShape) -> f64 {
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
    fn new(tile: TileId) -> Self {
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

    fn is_in_sight(&self, view: &LodView, elevations: Elevations) -> bool {
        let middle = (elevations.highest_m + elevations.lowest_m) / 2.0 * view.exaggeration;
        let relief = (elevations.highest_m - elevations.lowest_m) / 2.0 * view.exaggeration;
        let radius = self.radius * (1.0 + middle.abs() / SEMI_MINOR_AXIS_M) + relief;
        let offset = self.center + self.up * middle - view.eye;
        view.frustum_normals
            .iter()
            .all(|normal| normal.dot(offset) >= -radius)
            && self.is_above_horizon(view, elevations)
    }

    fn is_above_horizon(&self, view: &LodView, elevations: Elevations) -> bool {
        let eye = view.eye * FLATTENING_UNDONE;
        let occluder = SEMI_MAJOR_AXIS_M + view.occluder_height_m * view.exaggeration;
        let highest = elevations.highest_m.clamp(0.0, HIGHEST_ELEVATION_M);
        let highest = SEMI_MAJOR_AXIS_M + highest * view.exaggeration * FLATTENING_UNDONE.z;
        let horizon = (occluder / eye.length().max(occluder)).acos() + (occluder / highest).acos();
        eye.angle_between(self.center * FLATTENING_UNDONE) <= self.angular_radius + horizon
    }
}

fn cell_pixels(view: &LodView, tile: TileId, distance: f64) -> f64 {
    let cell_m = (tile.bounds().size / TILE_CELLS as f64).to_radians() * SEMI_MAJOR_AXIS_M;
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
    use crate::terrain::LOWEST_ELEVATION_M;

    const HALF_ANGLE_DEG: f64 = 25.0;

    fn looking(latitude: f64, longitude: f64, height: f64, tilt_deg: f64) -> LodView {
        let frame = Geodetic::new(latitude, longitude, height).enu_frame();
        let (sin_tilt, cos_tilt) = tilt_deg.to_radians().sin_cos();
        let forward = -frame.up * cos_tilt + frame.north * sin_tilt;
        let up = frame.up * sin_tilt + frame.north * cos_tilt;
        let half_angle = HALF_ANGLE_DEG.to_radians();
        let side = |axis: DVec3| forward * half_angle.sin() + axis * half_angle.cos();
        LodView {
            eye: frame.origin,
            ahead: frame.origin,
            frustum_normals: [
                side(frame.east),
                side(-frame.east),
                side(up),
                side(-up),
                forward,
            ],
            pixels_per_radian: 1000.0,
            exaggeration: 1.0,
            ground_height_m: 0.0,
            occluder_height_m: LOWEST_ELEVATION_M,
            capacity: 0,
        }
    }

    fn looking_down(latitude: f64, longitude: f64, height: f64) -> LodView {
        looking(latitude, longitude, height, 0.0)
    }

    fn flat(tile: TileId) -> Option<TileDetail> {
        Some(TileDetail {
            elevations: Elevations {
                lowest_m: 0.0,
                highest_m: 0.0,
            },
            steps: Vec::new(),
            shape: TileShape::new(tile),
            children: tile.children().map(TileShape::new),
        })
    }

    fn contains(tile: &TileId, latitude: f64, longitude: f64) -> bool {
        TileId::containing(tile.level, latitude, longitude) == *tile
    }

    #[test]
    fn requests_roots_before_anything_else() {
        let nothing = |_| None::<TileDetail>;
        let selection = select(&looking_down(0.0, 0.0, 1.0e6), nothing, |_| true);
        assert!(selection.draw.is_empty());
        assert_eq!(selection.missing.len(), 2);
    }

    #[test]
    fn detail_grows_as_the_camera_descends() {
        let mut previous = 0;
        for height in [5.0e8, 2.0e7, 3.0e6, 5.0e5, 2.0e4] {
            for (lat, lon) in [(-8.05, -34.9), (89.9, 10.0), (0.0, 179.99)] {
                let selection = select(&looking_down(lat, lon, height), flat, |t| t.level < 7);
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
            let selection = select(&looking_down(-8.05, -34.9, height), flat, |t| t.level < 7);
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
            |tile| flat(tile).filter(|_| tile.level == 0),
            |_| true,
        );
        assert!(selection.draw.iter().all(|tile| tile.id.level == 0));
        assert!(selection.missing.iter().all(|tile| tile.level == 1));
        assert!(!selection.missing.is_empty());
    }

    fn is_within(tile: TileId, ancestor: TileId) -> bool {
        std::iter::successors(Some(tile), |tile| tile.parent()).any(|tile| tile == ancestor)
    }

    fn assert_detail_holds(path: &[(f64, f64, f64)]) {
        const LOADS_PER_FRAME: usize = 3;
        let can_refine = |tile: TileId| tile.level < 12;
        let mut loaded: HashSet<TileId> = HashSet::new();
        let first = path[0];
        let start = looking(first.0, -34.9, first.1, first.2);
        let mut drawn: Vec<TileId> = loop {
            let selection = select(
                &start,
                |tile| flat(tile).filter(|_| loaded.contains(&tile)),
                can_refine,
            );
            if selection.missing.is_empty() {
                break selection.draw.iter().map(|tile| tile.id).collect();
            }
            loaded.extend(selection.missing);
        };
        for (frame, &(latitude, height, tilt)) in path.iter().enumerate() {
            let view = looking(latitude, -34.9, height, tilt);
            let selection = select(
                &view,
                |tile| flat(tile).filter(|_| loaded.contains(&tile)),
                can_refine,
            );
            let ideal = select(&view, flat, can_refine);
            for wanted in &ideal.draw {
                let was_drawn = drawn.iter().any(|tile| is_within(*tile, wanted.id));
                let is_coarser = selection
                    .draw
                    .iter()
                    .any(|tile| tile.id != wanted.id && is_within(wanted.id, tile.id));
                assert!(
                    !(was_drawn && is_coarser),
                    "frame {frame}: {:?} fell back",
                    wanted.id
                );
            }
            for tile in &selection.draw {
                assert!(
                    !selection
                        .draw
                        .iter()
                        .any(|other| other.id != tile.id && is_within(other.id, tile.id))
                );
            }
            drawn = selection.draw.iter().map(|tile| tile.id).collect();
            loaded.extend(selection.missing.iter().take(LOADS_PER_FRAME));
        }
    }

    fn there_and_back(steps: usize, pose: impl Fn(f64) -> (f64, f64, f64)) -> Vec<(f64, f64, f64)> {
        let out = (0..=steps).map(|step| step as f64 / steps as f64);
        out.clone().chain(out.rev()).map(pose).collect()
    }

    #[test]
    fn detail_holds_while_tilting_up_and_down() {
        assert_detail_holds(&there_and_back(60, |t| (-8.05, 2_000.0, 20.0 + 65.0 * t)));
    }

    #[test]
    fn detail_holds_while_moving_forward_and_back() {
        assert_detail_holds(&there_and_back(60, |t| (-8.05 + 0.3 * t, 2_000.0, 50.0)));
    }

    #[test]
    fn detail_holds_while_going_up_and_down() {
        assert_detail_holds(&there_and_back(60, |t| (-8.05, 500.0 + 8_000.0 * t, 60.0)));
    }

    #[test]
    fn far_side_of_the_planet_is_culled() {
        let selection = select(&looking_down(0.0, 0.0, 1.0e7), flat, |t| t.level < 7);
        assert!(
            !selection
                .draw
                .iter()
                .any(|t| t.id.level > 0 && contains(&t.id, 0.0, 179.0))
        );
    }

    #[test]
    fn low_flights_ignore_the_terrain_far_beyond_the_horizon() {
        for latitude in [0.0, -45.0, 88.0] {
            let view = LodView {
                occluder_height_m: -450.0,
                ..looking(latitude, -34.9, 160.0, 88.0)
            };
            let distance = |tile: &DrawTile| {
                Observer::new(view.eye).distance(&view, tile.id, &TileShape::new(tile.id))
            };
            let selection = select(&view, flat, |t| t.level < 7);
            assert!(!selection.draw.is_empty());
            assert!(selection.draw.iter().all(|tile| distance(tile) < 250_000.0));
        }
    }

    #[test]
    fn surroundings_cover_the_tiles_behind_the_camera() {
        let view = LodView {
            capacity: 400,
            ..looking(-8.05, -34.9, 200.0, 85.0)
        };
        let selection = select(&view, flat, |t| t.level < 12);
        let behind = Geodetic::new(-8.10, -34.9, 0.0);
        let is_behind = |tile: &TileId| contains(tile, behind.latitude_deg, behind.longitude_deg);
        assert!(!selection.draw.iter().any(|tile| is_behind(&tile.id)));
        for level in 0..=12 {
            assert!(
                selection
                    .kept
                    .iter()
                    .any(|tile| tile.level == level && is_behind(tile)),
                "{level}"
            );
        }
    }

    #[test]
    fn visible_tiles_are_requested_before_the_surroundings() {
        let view = LodView {
            capacity: 400,
            ..looking(-8.05, -34.9, 200.0, 85.0)
        };
        let loaded = |tile: TileId| flat(tile).filter(|_| tile.level < 11);
        let alone = select(
            &LodView {
                capacity: 0,
                ..view
            },
            loaded,
            |t| t.level < 12,
        );
        let view = LodView {
            capacity: 400,
            ..looking(-8.05, -34.9, 200.0, 85.0)
        };
        let selection = select(&view, loaded, |t| t.level < 12);
        assert!(!alone.missing.is_empty());
        assert!(selection.missing.len() > alone.missing.len());
        assert_eq!(selection.missing[..alone.missing.len()], alone.missing);
    }

    #[test]
    fn surroundings_respect_the_capacity_and_keep_every_parent() {
        let view = LodView {
            capacity: 90,
            ..looking(-8.05, -34.9, 200.0, 85.0)
        };
        let alone = select(
            &LodView {
                capacity: 0,
                ..view
            },
            flat,
            |t| t.level < 12,
        );
        let view = LodView {
            capacity: 90,
            ..looking(-8.05, -34.9, 200.0, 85.0)
        };
        let selection = select(&view, flat, |t| t.level < 12);
        assert!(selection.kept.len() <= alone.kept.len().max(90));
        for tile in &selection.kept {
            assert!(tile.parent().is_none_or(|p| selection.kept.contains(&p)));
        }
    }

    #[test]
    fn a_moving_camera_prepares_the_terrain_ahead() {
        let still = LodView {
            capacity: 4000,
            ..looking(-8.05, -34.9, 200.0, 85.0)
        };
        let ahead = Geodetic::new(-7.5, -34.9, 200.0).to_ecef();
        let finest = |ahead: DVec3| {
            let view = LodView {
                ahead,
                capacity: 4000,
                ..looking(-8.05, -34.9, 200.0, 85.0)
            };
            select(&view, flat, |t| t.level < 12)
                .kept
                .iter()
                .filter(|tile| contains(tile, -7.5, -34.9))
                .map(|tile| tile.level)
                .max()
        };
        assert!(finest(ahead) > finest(still.eye));
    }

    #[test]
    fn simplified_meshes_stay_within_a_pixel_of_the_measured_relief() {
        let tile = TileId::containing(12, -8.05, -34.9);
        let field = Heightfield::from_fn(|column, row| {
            (column as f32 * 0.13).sin() * 40.0 + (row as f32 * 0.09).cos() * 30.0
        });
        let detail = TileDetail::new(tile, &field);
        let view = looking(-8.3, -34.9, 300.0, 88.0);
        let selection = select(
            &view,
            |id| {
                if id == tile {
                    Some(TileDetail::new(tile, &field))
                } else {
                    flat(id)
                }
            },
            |t| t.level < 12 && contains(&tile, -8.05, -34.9),
        );
        for drawn in selection.draw.iter().filter(|drawn| drawn.id == tile) {
            let step = detail
                .steps
                .iter()
                .find(|step| step.stride == drawn.stride)
                .unwrap();
            assert!(step.peak_error_m <= drawn.tolerance_m);
        }
        assert!(detail.steps.windows(2).all(|pair| {
            pair[0].typical_error_m <= pair[1].typical_error_m
                && pair[0].peak_error_m <= pair[1].peak_error_m
                && pair[0].curve_error_m <= pair[1].curve_error_m
        }));
    }
}
