mod detail;
mod visibility;

use std::borrow::Borrow;
use std::collections::HashSet;

use glam::DVec3;

use crate::geodesy::SEMI_MAJOR_AXIS_M;
use crate::mesh::GridStride;
use crate::tile::{TILE_CELLS, TileId};
pub use detail::{DetailStep, Elevations, TileDetail};
use visibility::Observer;

const MAX_CELL_PIXELS: f64 = 1.5;
const MAX_TYPICAL_ERROR_PIXELS: f64 = 0.35;
const MAX_PEAK_ERROR_PIXELS: f64 = 2.0;
const MAX_SEA_ERROR_PIXELS: f64 = 0.1;
const NARROWEST_PARALLEL: f64 = 0.1;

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
mod tests;
