use glam::DVec2;

use super::floors::URBAN_LIFT_M;
use super::mesh::{lowest_ground_m, quay_reach};
use super::quay_reach::QuayReach;
use super::{DetailTile, FloorKind};
use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;
use crate::vector_tiles::LongitudeLatitude;

struct Paved {
    low: DVec2,
    high: DVec2,
    outline: Vec<DVec2>,
}

pub struct RaisedGround {
    frame: EnuFrame,
    quays: QuayReach,
    paved: Vec<Paved>,
}

fn is_inside(at: DVec2, outline: &[DVec2]) -> bool {
    let mut inside = false;
    for (index, start) in outline.iter().enumerate() {
        let end = outline[(index + 1) % outline.len()];
        if (start.y > at.y) != (end.y > at.y)
            && at.x < (end.x - start.x) * (at.y - start.y) / (end.y - start.y) + start.x
        {
            inside = !inside;
        }
    }
    inside
}

impl RaisedGround {
    pub fn new(tile: TileId, content: &DetailTile) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let flat = |[longitude, latitude]: LongitudeLatitude| {
            frame
                .from_ecef(Geodetic::new(latitude, longitude, 0.0).to_ecef())
                .truncate()
        };
        let paved = content
            .floors
            .iter()
            .filter(|floor| floor.kind == FloorKind::Urban)
            .filter_map(|floor| floor.rings.first())
            .map(|ring| {
                let outline: Vec<DVec2> = ring.iter().map(|point| flat(*point)).collect();
                Paved {
                    low: outline.iter().copied().fold(DVec2::INFINITY, DVec2::min),
                    high: outline
                        .iter()
                        .copied()
                        .fold(DVec2::NEG_INFINITY, DVec2::max),
                    outline,
                }
            })
            .collect();
        let quays = quay_reach(content.every_quay().iter().map(|quay| quay.map(flat)));
        Self {
            frame,
            quays,
            paved,
        }
    }

    pub fn height_m(&self, latitude: f64, longitude: f64, terrain_m: f64) -> f64 {
        let at = self
            .frame
            .from_ecef(Geodetic::new(latitude, longitude, 0.0).to_ecef())
            .truncate();
        let is_paved = self.paved.iter().any(|paved| {
            at.cmpge(paved.low).all() && at.cmple(paved.high).all() && is_inside(at, &paved.outline)
        });
        if !is_paved {
            return terrain_m;
        }
        terrain_m.max(lowest_ground_m(&self.quays, at)) + URBAN_LIFT_M
    }
}
