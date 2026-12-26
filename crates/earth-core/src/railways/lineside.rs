use glam::DVec2;

use super::builder::{
    Builder, CONCRETE, Color, MASONRY, NEAR, Node, PLAIN, Paint, Site, rectangle,
};
use super::mesh::RailwayDetail;
use super::track::{BALLAST_TOP_M, DECK_DEPTH_M, RAIL_TOP_M, every};
use super::{RailwayTile, Support, Wall, WallKind};

const MAST_HEIGHT_M: f64 = 6.8;
const ARM_M: f64 = 6.35;
const PIER_LENGTH_M: f64 = 1.3;
const CAP_DEPTH_M: f64 = 0.55;
const WALL_THICKNESS_M: f64 = 0.2;
const FENCE_POST_M: f64 = 3.0;
const PORTAL_HEIGHT_M: f64 = 6.0;
const PORTAL_PILLAR_M: f64 = 0.9;

const MAST_COLOR: Color = [0.17, 0.18, 0.18];
const PIER_COLOR: Color = [0.33, 0.32, 0.28];
const WALL_COLOR: Color = [0.38, 0.33, 0.26];
const COPING_COLOR: Color = [0.28, 0.26, 0.22];
const FENCE_COLOR: Color = [0.16, 0.18, 0.17];
const DARK: Color = [0.006, 0.006, 0.007];

fn facing(heading: f64) -> DVec2 {
    let (sin, cos) = heading.to_radians().sin_cos();
    DVec2::new(sin, cos)
}

pub fn build(builder: &mut Builder, site: &Site, content: &RailwayTile, detail: RailwayDetail) {
    for mast in &content.masts {
        let foot = site.node(mast.place);
        let towards = facing(mast.heading);
        let paint = Paint::new(MAST_COLOR, PLAIN);
        builder.block(
            rectangle(foot.at, towards, 0.24, 0.24),
            foot,
            [-0.3, RAIL_TOP_M + MAST_HEIGHT_M],
            paint,
        );
        let middle = foot.at + towards * (mast.reach / 2.0);
        builder.block(
            rectangle(middle, towards, 0.09, mast.reach),
            foot,
            [RAIL_TOP_M + ARM_M, RAIL_TOP_M + ARM_M + 0.09],
            paint,
        );
    }
    for pier in &content.piers {
        build_pier(builder, site, pier);
    }
    for portal in &content.portals {
        build_portal(builder, site, portal);
    }
    for wall in &content.walls {
        build_wall(builder, &site.nodes(&wall.points), wall, detail);
    }
}

fn build_pier(builder: &mut Builder, site: &Site, pier: &Support) {
    let deck = site.node(pier.place);
    let below = Node {
        ground: site.ground(deck.at),
        lift: 0.0,
        ..deck
    };
    let forward = facing(pier.heading);
    let paint = Paint::new(PIER_COLOR, CONCRETE);
    let soffit = deck.corner(BALLAST_TOP_M - 0.18 - DECK_DEPTH_M);
    let column = rectangle(deck.at, forward, pier.width * 0.55, PIER_LENGTH_M);
    let cap = rectangle(deck.at, forward, pier.width + 0.8, PIER_LENGTH_M + 0.3);
    for (index, start) in column.iter().enumerate() {
        let end = column[(index + 1) % column.len()];
        let foot = |at: DVec2| Node { at, ..below }.corner(-1.0);
        let head = |at: DVec2| {
            let mut corner = soffit;
            corner.at = at;
            corner.above -= CAP_DEPTH_M;
            corner
        };
        builder.quad([foot(*start), foot(end), head(end), head(*start)], paint);
    }
    let top = BALLAST_TOP_M - 0.18 - DECK_DEPTH_M;
    builder.block(cap, deck, [top - CAP_DEPTH_M, top], paint);
}

fn build_portal(builder: &mut Builder, site: &Site, portal: &Support) {
    let mouth = site.node(portal.place);
    let inward = facing(portal.heading);
    let across = inward.perp();
    let half = portal.width / 2.0;
    let paint = Paint::new(PIER_COLOR, CONCRETE);
    for side in [-1.0, 1.0] {
        let centre = mouth.at + across * (side * (half + PORTAL_PILLAR_M / 2.0));
        builder.block(
            rectangle(centre, inward, PORTAL_PILLAR_M, 1.4),
            mouth,
            [-0.5, PORTAL_HEIGHT_M],
            paint,
        );
    }
    builder.block(
        rectangle(mouth.at, inward, portal.width + 2.0 * PORTAL_PILLAR_M, 1.4),
        mouth,
        [PORTAL_HEIGHT_M, PORTAL_HEIGHT_M + 1.1],
        paint,
    );
    let at = |side: f64, height: f64| {
        mouth
            .moved(inward * 0.6 + across * (side * half))
            .corner(height)
    };
    builder.quad(
        [
            at(-1.0, 0.0),
            at(1.0, 0.0),
            at(1.0, PORTAL_HEIGHT_M),
            at(-1.0, PORTAL_HEIGHT_M),
        ],
        Paint::new(DARK, PLAIN),
    );
}

fn build_wall(builder: &mut Builder, path: &[Node], wall: &Wall, detail: RailwayDetail) {
    if path.len() < 2 {
        return;
    }
    let half = WALL_THICKNESS_M / 2.0;
    match wall.kind {
        WallKind::Wall => {
            let paint = Paint::new(WALL_COLOR, MASONRY);
            builder.sweep(path, &[(-half, -0.4), (-half, wall.height)], paint);
            builder.sweep(path, &[(half, wall.height), (half, -0.4)], paint);
            builder.sweep(
                path,
                &[(-half, wall.height), (half, wall.height)],
                Paint::new(COPING_COLOR, CONCRETE),
            );
        }
        WallKind::Fence => {
            let paint = Paint::new(FENCE_COLOR, PLAIN);
            every(path, FENCE_POST_M, |node, along| {
                builder.block(
                    rectangle(node.at, along, 0.08, 0.08),
                    node,
                    [-0.2, wall.height],
                    paint,
                );
            });
            builder.sweep(
                path,
                &[(0.0, wall.height - 0.08), (0.0, wall.height)],
                paint,
            );
            if detail == RailwayDetail::Near {
                for share in [0.25, 0.5, 0.75] {
                    let height = wall.height * share;
                    builder.sweep(
                        path,
                        &[(0.0, height - 0.025), (0.0, height + 0.025)],
                        paint.of(NEAR),
                    );
                }
            }
        }
    }
}
