use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock};

use glam::{DVec2, DVec3};

use super::line::laid_lift_m;
use super::{Section, StreetSurface, drawn_sections, look_of, surface_lift_m, tile_frame};
use crate::data_file::DataError;
use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;
use crate::vector_tiles::{Street, StreetClass, StreetStore};

mod roughness;

const LEVEL: u8 = 14;
const CELL_M: f64 = 24.0;
const KEPT_TILES: usize = 1_536;
const BORDER_REACH_DEG: f64 = 0.0004;
const EDGE_TOLERANCE: f64 = -1e-6;
const WIDER_CLASS_COVERS_M: f64 = 0.3;
const INSIDE_THE_EDGE_M: f64 = 0.3;
const WEAR_BITS: u32 = 3;

#[derive(Clone, Copy, Debug)]
pub struct RoadPoint {
    pub height_m: f64,
    pub lift_m: f64,
    pub normal: DVec3,
    pub class: StreetClass,
    pub surface: StreetSurface,
    pub is_bridge: bool,
    pub from_axis_m: f64,
    pub half_width_m: f64,
    pub bump_m: f64,
}

struct Road {
    sections: Vec<Section>,
    half_width_m: f64,
    class: StreetClass,
    surface: StreetSurface,
    is_bridge: bool,
    wear: u32,
}

struct TileRoads {
    frame: EnuFrame,
    roads: Vec<Road>,
    cells: HashMap<(i32, i32), Vec<(u32, u32)>>,
}

pub struct RoadNetwork {
    store: StreetStore,
    tiles: RwLock<HashMap<TileId, Arc<TileRoads>>>,
}

struct Hit<'a> {
    road: &'a Road,
    height_m: f64,
    normal: DVec3,
    from_axis_m: f64,
}

impl RoadNetwork {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        Ok(Self {
            store: StreetStore::open(regions)?,
            tiles: RwLock::default(),
        })
    }

    pub fn road_at(
        &self,
        latitude_deg: f64,
        longitude_deg: f64,
        not_above_m: f64,
    ) -> Option<RoadPoint> {
        let mut best: Option<RoadPoint> = None;
        for tile in tiles_around(latitude_deg, longitude_deg) {
            if !self.store.covers(tile) {
                continue;
            }
            let roads = self.tile(tile);
            let found = roads.point_at(latitude_deg, longitude_deg, not_above_m);
            if let Some(found) = found
                && best.is_none_or(|best| found.height_m > best.height_m)
            {
                best = Some(found);
            }
        }
        best
    }

    pub fn ground_under(&self, latitude_deg: f64, longitude_deg: f64) -> Option<f64> {
        let road = self.road_at(latitude_deg, longitude_deg, f64::INFINITY)?;
        (road.from_axis_m < road.half_width_m - INSIDE_THE_EDGE_M)
            .then(|| road.height_m - laid_lift_m(road.class.draw_order()))
    }

    fn tile(&self, tile: TileId) -> Arc<TileRoads> {
        let cached = self.tiles.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = cached.get(&tile) {
            return found.clone();
        }
        drop(cached);
        let streets = self
            .store
            .load(tile)
            .map(|content| content.streets)
            .unwrap_or_default();
        let roads = Arc::new(TileRoads::new(tile, &streets));
        let mut tiles = self.tiles.write().unwrap_or_else(PoisonError::into_inner);
        if tiles.len() >= KEPT_TILES {
            tiles.clear();
        }
        tiles.insert(tile, roads.clone());
        roads
    }
}

fn tiles_around(latitude: f64, longitude: f64) -> Vec<TileId> {
    let mut tiles = vec![TileId::containing(LEVEL, latitude, longitude)];
    for north in [-BORDER_REACH_DEG, BORDER_REACH_DEG] {
        for east in [-BORDER_REACH_DEG, BORDER_REACH_DEG] {
            let tile = TileId::containing(LEVEL, latitude + north, longitude + east);
            if !tiles.contains(&tile) {
                tiles.push(tile);
            }
        }
    }
    tiles
}

fn cell_of(at: DVec2) -> (i32, i32) {
    (
        (at.x / CELL_M).floor() as i32,
        (at.y / CELL_M).floor() as i32,
    )
}

impl TileRoads {
    fn new(tile: TileId, streets: &[Street]) -> Self {
        let frame = tile_frame(tile);
        let mut roads = Vec::new();
        let mut cells: HashMap<(i32, i32), Vec<(u32, u32)>> = HashMap::new();
        for street in streets {
            if street.tunnel || street.axis.is_empty() {
                continue;
            }
            let sections = drawn_sections(&frame, street, &|_, _| 0.0);
            let half_width_m = street.width_m() / 2.0;
            for (piece, pair) in sections.windows(2).enumerate() {
                let reach = DVec2::splat(half_width_m * 1.5);
                let low = cell_of(pair[0].position.min(pair[1].position) - reach);
                let high = cell_of(pair[0].position.max(pair[1].position) + reach);
                for x in low.0..=high.0 {
                    for y in low.1..=high.1 {
                        let entry = (roads.len() as u32, piece as u32);
                        cells.entry((x, y)).or_default().push(entry);
                    }
                }
            }
            roads.push(Road {
                sections,
                half_width_m,
                class: street.class,
                surface: StreetSurface::of(street.class, street.marks.surface.as_deref()),
                is_bridge: street.bridge,
                wear: look_of(street) & WEAR_BITS,
            });
        }
        Self {
            frame,
            roads,
            cells,
        }
    }

    fn point_at(&self, latitude: f64, longitude: f64, not_above_m: f64) -> Option<RoadPoint> {
        let frame = &self.frame;
        let ground = frame.from_ecef(Geodetic::new(latitude, longitude, 0.0).to_ecef());
        let at = ground.truncate();
        let mut found: Vec<(f64, Hit)> = Vec::new();
        for &(road, piece) in self.cells.get(&cell_of(at))? {
            let road = &self.roads[road as usize];
            let pair = &road.sections[piece as usize..=piece as usize + 1];
            let Some(hit) = hit(road, [&pair[0], &pair[1]], at) else {
                continue;
            };
            let lift = surface_lift_m(road.class.draw_order());
            let height = hit.height_m - ground.z + lift;
            if height <= not_above_m {
                found.push((height, hit));
            }
        }
        let top = found
            .iter()
            .fold(f64::NEG_INFINITY, |top, (height, _)| top.max(*height));
        let (height_m, hit) = found
            .into_iter()
            .filter(|(height, _)| top - height < WIDER_CLASS_COVERS_M)
            .max_by(|a, b| {
                let order = |hit: &Hit| hit.road.class.draw_order();
                order(&a.1).cmp(&order(&b.1)).then(a.0.total_cmp(&b.0))
            })?;
        let normal = frame.east * hit.normal.x + frame.north * hit.normal.y;
        Some(RoadPoint {
            height_m,
            lift_m: surface_lift_m(hit.road.class.draw_order()),
            normal: (normal + frame.up * hit.normal.z).normalize(),
            class: hit.road.class,
            surface: hit.road.surface,
            is_bridge: hit.road.is_bridge,
            from_axis_m: hit.from_axis_m,
            half_width_m: hit.road.half_width_m,
            bump_m: roughness::bump_m(hit.road.surface, hit.road.wear, latitude, longitude),
        })
    }
}

fn hit<'a>(road: &'a Road, [a, b]: [&Section; 2], at: DVec2) -> Option<Hit<'a>> {
    let half = road.half_width_m;
    let corner = |section: &Section, across: f64| {
        let height = if across == 0.0 {
            section.centre_m
        } else {
            section.edge_m(across)
        };
        section.along_side(across).extend(height)
    };
    let along = b.position - a.position;
    for [left, right] in [[half, 0.0], [0.0, -half]] {
        let triangles = [
            [corner(a, left), corner(a, right), corner(b, left)],
            [corner(b, left), corner(a, right), corner(b, right)],
        ];
        for [p, q, r] in triangles {
            let (u, v, w) = (q - p, r - p, at - p.truncate());
            let area = u.truncate().perp_dot(v.truncate());
            if area.abs() < 1e-9 {
                continue;
            }
            let s = w.perp_dot(v.truncate()) / area;
            let t = u.truncate().perp_dot(w) / area;
            if s < EDGE_TOLERANCE || t < EDGE_TOLERANCE || s + t > 1.0 - EDGE_TOLERANCE {
                continue;
            }
            let mut normal = u.cross(v);
            if normal.z < 0.0 {
                normal = -normal;
            }
            return Some(Hit {
                road,
                height_m: p.z + u.z * s + v.z * t,
                normal: normal.normalize_or(DVec3::Z),
                from_axis_m: along.normalize_or_zero().perp_dot(at - a.position).abs(),
            });
        }
    }
    None
}

#[cfg(test)]
mod tests;
