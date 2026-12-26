use glam::DVec2;

use super::builder::{
    Builder, CONCRETE, Color, GLASS, LAMP, MASONRY, Node, PAVING, PLAIN, Paint, Site, rectangle,
};
use super::track::every;
use super::{House, Platform, RailwayTile, Roof};

const EDGE_INSET_M: f64 = 0.55;
const LINE_WIDTH_M: f64 = 0.13;
const COPING_WIDTH_M: f64 = 0.32;
const RAISED_ABOVE_M: f64 = 1.0;
const ROOF_DEPTH_M: f64 = 0.22;
const OVERHANG_M: f64 = 0.2;
const DOOR_HEIGHT_M: f64 = 2.4;

const PLATFORM_TOP: Color = [0.27, 0.25, 0.23];
const PLATFORM_SIDE: Color = [0.24, 0.23, 0.20];
const COPING: Color = [0.55, 0.53, 0.47];
const YELLOW: Color = [0.80, 0.52, 0.01];
const ROOF_TOP: Color = [0.26, 0.28, 0.29];
const ROOF_UNDER: Color = [0.52, 0.36, 0.09];
const FASCIA: Color = [0.34, 0.32, 0.27];
const NAME_BAND: Color = [0.03, 0.07, 0.24];
const POST: Color = [0.37, 0.35, 0.30];
const LAMP_COLOR: Color = [0.85, 0.80, 0.66];
const HOUSE_WALL: Color = [0.52, 0.47, 0.37];
const HOUSE_ROOF: Color = [0.22, 0.23, 0.24];
const DOOR: Color = [0.03, 0.06, 0.10];
const WINDOW: Color = [0.05, 0.09, 0.12];

pub fn build(builder: &mut Builder, site: &Site, content: &RailwayTile) {
    for platform in &content.platforms {
        build_platform(builder, site, platform);
    }
    for roof in &content.roofs {
        build_roof(builder, site, roof);
    }
    for house in &content.houses {
        build_house(builder, site, house);
    }
}

fn build_platform(builder: &mut Builder, site: &Site, platform: &Platform) {
    let ring = site.nodes(&platform.ring);
    if ring.len() < 3 {
        return;
    }
    let top = platform.height;
    let side = Paint::new(PLATFORM_SIDE, CONCRETE);
    builder.cap(&ring, top, Paint::new(PLATFORM_TOP, PAVING));
    let is_raised = ring.iter().all(|node| node.lift > RAISED_ABOVE_M);
    let foot = if is_raised { -0.6 } else { -0.5 };
    builder.walls(&ring, [foot, top], side);
    if is_raised {
        builder.cap(&ring, foot, side);
    }
    for edge in &platform.edges {
        let [start, end] = edge.map(|spot| site.node(spot));
        let along = (end.at - start.at).normalize_or_zero();
        if along == DVec2::ZERO {
            continue;
        }
        let inward = along.perp();
        let mut strip = |from: f64, width: f64, height: f64, color: Color| {
            let at = |node: Node, inset: f64| node.moved(inward * inset).corner(height);
            builder.quad(
                [
                    at(start, from),
                    at(end, from),
                    at(end, from + width),
                    at(start, from + width),
                ],
                Paint::new(color, PAVING),
            );
        };
        strip(0.0, COPING_WIDTH_M, top + 0.012, COPING);
        strip(EDGE_INSET_M, LINE_WIDTH_M, top + 0.014, YELLOW);
    }
}

fn build_roof(builder: &mut Builder, site: &Site, roof: &Roof) {
    let mut ring = site.nodes(&roof.ring);
    if ring.len() < 3 {
        return;
    }
    let lift = ring.iter().map(|node| node.lift).sum::<f64>() / ring.len() as f64;
    ring.iter_mut().for_each(|node| node.lift = lift);
    let under = roof.height;
    let top = under + ROOF_DEPTH_M;
    builder.cap(&ring, under, Paint::new(ROOF_UNDER, PLAIN));
    builder.cap(&ring, top, Paint::new(ROOF_TOP, CONCRETE));
    builder.walls(
        &ring,
        [under - OVERHANG_M, top + 0.05],
        Paint::new(FASCIA, CONCRETE),
    );
    for spot in &roof.posts {
        let post = Node {
            lift,
            ..site.node(*spot)
        };
        builder.block(
            rectangle(post.at, DVec2::X, 0.42, 0.42),
            post,
            [roof.floor, under],
            Paint::new(POST, CONCRETE),
        );
        builder.block(
            rectangle(post.at, DVec2::X, 0.5, 0.9),
            post,
            [under - 0.09, under - 0.01],
            Paint::new(LAMP_COLOR, LAMP),
        );
    }
}

fn build_house(builder: &mut Builder, site: &Site, house: &House) {
    let ring = site.nodes(&house.ring);
    if ring.len() < 3 {
        return;
    }
    let floor = ring.iter().map(|node| node.ground).fold(f64::MIN, f64::max);
    let level: Vec<Node> = ring
        .iter()
        .map(|node| Node {
            ground: floor,
            ..*node
        })
        .collect();
    builder.walls(
        &level,
        [-1.0, house.height],
        Paint::new(HOUSE_WALL, MASONRY),
    );
    builder.cap(
        &level,
        house.height + 0.25,
        Paint::new(HOUSE_ROOF, CONCRETE),
    );
    builder.walls(
        &level,
        [house.height, house.height + 0.25],
        Paint::new(NAME_BAND, PLAIN),
    );
    let centre = level.iter().map(|node| node.at).sum::<DVec2>() / level.len() as f64;
    for (index, start) in level.iter().enumerate() {
        let end = level[(index + 1) % level.len()];
        let path = [*start, end];
        let along = (end.at - start.at).normalize_or_zero();
        let mut outward = along.perp();
        if outward.dot(start.at - centre) < 0.0 {
            outward = -outward;
        }
        let mut panel = |node: Node, width: f64, height: [f64; 2], paint: Paint| {
            let at = |side: f64, up: f64| {
                node.moved(along * (side * width / 2.0) + outward * 0.03)
                    .corner(up)
            };
            builder.quad(
                [
                    at(-1.0, height[0]),
                    at(1.0, height[0]),
                    at(1.0, height[1]),
                    at(-1.0, height[1]),
                ],
                paint,
            );
        };
        if index == 0 {
            let middle = start.towards(end, 0.5);
            panel(middle, 2.6, [0.0, DOOR_HEIGHT_M], Paint::new(DOOR, GLASS));
        } else {
            every(&path, 2.8, |node, _| {
                panel(node, 1.4, [1.1, 2.4], Paint::new(WINDOW, GLASS));
            });
        }
    }
}
