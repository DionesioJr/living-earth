use glam::{DVec2, DVec3};

use super::bridges::{self, Deck};
use super::builder::{Builder, DetailVertex, Point};
use super::quay_reach::QuayReach;
use super::wires::{self, WireVertex};
use super::{
    DetailObject, DetailTile, PropKind, crossings, edges, floors, hall, quays, rope_way, rose,
    terraces,
};
use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;
use crate::vector_tiles::LongitudeLatitude;

const LOWEST_GROUND_M: f64 = 0.6;
const QUAY_GROUND_M: f64 = 1.7;
const QUAY_LEVEL_WITHIN_M: f64 = 30.0;
const QUAY_FADES_AT_M: f64 = 60.0;
const OBJECT_LIFT_M: f64 = 0.45;

pub struct Site<'a> {
    frame: EnuFrame,
    ground_m: &'a dyn Fn(f64, f64) -> f64,
    quays: QuayReach,
}

#[derive(Clone, Copy, Debug)]
pub struct DetailPlacement {
    pub kind: PropKind,
    pub position: [f32; 3],
    pub ground: f32,
    pub heading: f32,
    pub stretch: f32,
    pub shelter: bool,
}

pub struct DetailMesh {
    pub center: DVec3,
    pub axes: [DVec3; 3],
    pub vertices: Vec<DetailVertex>,
    pub indices: Vec<u32>,
    pub upright_from: u32,
    pub placements: Vec<DetailPlacement>,
    pub wires: Vec<WireVertex>,
}

pub(super) fn quay_reach(quays: impl IntoIterator<Item = [DVec2; 2]>) -> QuayReach {
    QuayReach::new(quays, QUAY_FADES_AT_M)
}

pub(super) fn lowest_ground_m(quays: &QuayReach, at: DVec2) -> f64 {
    let distance = quays.distance_m(at);
    let faded = (distance - QUAY_LEVEL_WITHIN_M) / (QUAY_FADES_AT_M - QUAY_LEVEL_WITHIN_M);
    QUAY_GROUND_M + (LOWEST_GROUND_M - QUAY_GROUND_M) * faded.clamp(0.0, 1.0)
}

impl Site<'_> {
    pub fn flatten(&self, points: &[LongitudeLatitude]) -> Vec<DVec2> {
        points
            .iter()
            .map(|[longitude, latitude]| {
                let position = Geodetic::new(*latitude, *longitude, 0.0).to_ecef();
                self.frame.from_ecef(position).truncate()
            })
            .collect()
    }

    pub fn ground(&self, at: DVec2) -> f64 {
        let place = Geodetic::from_ecef(self.frame.to_ecef(at.extend(0.0)));
        (self.ground_m)(place.latitude_deg, place.longitude_deg)
            .max(lowest_ground_m(&self.quays, at))
    }

    pub fn point(&self, at: DVec2, above: f64) -> Point {
        Point::new(at, self.ground(at), above)
    }

    fn place(&self, object: &DetailObject, decks: &[Deck]) -> DetailPlacement {
        let at = self.flatten(&[object.point])[0];
        let deck = decks.iter().find(|deck| deck.contains(at));
        let point = match deck {
            Some(deck) => Point::new(at, deck.height(at), 0.14),
            None if object.kind == PropKind::WaterStairs => Point::new(at, self.ground(at), 0.55),
            None => self.point(at, OBJECT_LIFT_M + object.raise_m),
        };
        DetailPlacement {
            kind: object.kind,
            position: [at.x as f32, at.y as f32, (point.above + point.curve) as f32],
            ground: point.ground as f32,
            heading: object.heading.to_radians() as f32,
            stretch: object.length_m.unwrap_or(0.0) as f32,
            shelter: object.shelter,
        }
    }
}

impl DetailMesh {
    pub fn build(tile: TileId, content: &DetailTile, ground_m: &dyn Fn(f64, f64) -> f64) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let mut site = Site {
            frame,
            ground_m,
            quays: QuayReach::default(),
        };
        let quays: Vec<[DVec2; 2]> = content
            .quays
            .iter()
            .chain(&content.nearby_quays)
            .map(|quay| {
                let ends = site.flatten(quay);
                [ends[0], ends[1]]
            })
            .collect();
        site.quays = quay_reach(quays);
        let mut builder = Builder::default();
        floors::pave(&mut builder, &site, &content.floors);
        rose::paint(&mut builder, &site, &content.roses);
        crossings::paint(&mut builder, &site, &content.crossings);
        let upright_from = builder.indices.len() as u32;
        quays::build(&mut builder, &site, &content.quays);
        edges::build(&mut builder, &site, &content.edges);
        hall::build(&mut builder, &site, &content.halls);
        terraces::build(&mut builder, &site, &content.terraces);
        rope_way::raise_masts(&mut builder, &site, &content.ropeways);
        let mut cables = wires::string(&site, &content.wires);
        cables.extend(rope_way::cables(&site, &content.ropeways));
        let mut decks = Vec::new();
        for bridge in &content.bridges {
            if let Some(deck) = Deck::new(&site, bridge) {
                if bridge.home {
                    bridges::build(&mut builder, &site, bridge, &deck);
                }
                decks.push(deck);
            }
        }
        let placements = content
            .objects
            .iter()
            .map(|object| site.place(object, &decks))
            .collect();
        Self {
            center: frame.origin,
            axes: [frame.east, frame.north, frame.up],
            vertices: builder.vertices,
            indices: builder.indices,
            upright_from,
            placements,
            wires: cables,
        }
    }
}
