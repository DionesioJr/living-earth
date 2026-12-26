use glam::DVec3;

use super::builder::{Builder, RailVertex, Site};
use super::{RailwayTile, lineside, stations, track};
use crate::geodesy::Geodetic;
use crate::tile::TileId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailwayDetail {
    Near,
    Far,
}

pub struct RailwayMesh {
    pub center: DVec3,
    pub axes: [DVec3; 3],
    pub vertices: Vec<RailVertex>,
    pub indices: Vec<u32>,
}

impl RailwayMesh {
    pub fn build(
        tile: TileId,
        layers: &[RailwayTile],
        detail: RailwayDetail,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let mut builder = Builder::default();
        for content in layers {
            let site = Site::new(frame, &content.spans, ground_m);
            for line in &content.tracks {
                track::build(&mut builder, line, &site.nodes(&line.points), detail);
            }
            lineside::build(&mut builder, &site, content, detail);
            stations::build(&mut builder, &site, content);
        }
        Self {
            center: frame.origin,
            axes: [frame.east, frame.north, frame.up],
            vertices: builder.vertices,
            indices: builder.indices,
        }
    }

    pub fn solids(
        tile: TileId,
        layers: &[RailwayTile],
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Self {
        let solid: Vec<RailwayTile> = layers
            .iter()
            .map(|content| RailwayTile {
                spans: content.spans.clone(),
                tracks: content
                    .tracks
                    .iter()
                    .filter(|line| line.bed == super::Bed::Deck)
                    .cloned()
                    .collect(),
                piers: content.piers.clone(),
                platforms: content.platforms.clone(),
                roofs: content.roofs.clone(),
                houses: content.houses.clone(),
                walls: content.walls.clone(),
                ..RailwayTile::default()
            })
            .collect();
        Self::build(tile, &solid, RailwayDetail::Far, ground_m)
    }
}
