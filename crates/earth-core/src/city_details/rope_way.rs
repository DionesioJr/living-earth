use glam::DVec2;

use super::Ropeway;
use super::builder::{Builder, Color, PLAIN, Point, WEATHERED_METAL};
use super::mesh::Site;
use super::wires::{self, WireVertex};

const STEEL: Color = [0.42, 0.44, 0.45];
const YELLOW: Color = [0.72, 0.45, 0.015];
const FOOTING: Color = [0.33, 0.31, 0.27];
const MAST_M: f64 = 0.7;
const ARM_M: f64 = 5.0;
const ARM_DEPTH_M: f64 = 0.45;
const CABLE_ASIDE_M: f64 = 2.2;
const CABLE_WIDTH_M: f64 = 0.09;
const FOOTING_M: f64 = 2.0;

fn ends_of(site: &Site, ropeway: &Ropeway) -> Option<[DVec2; 2]> {
    let flat = site.flatten(&ropeway.line);
    (flat[0].distance(flat[1]) >= 1.0).then(|| [flat[0], flat[1]])
}

pub(super) fn raise_masts(builder: &mut Builder, site: &Site, ropeways: &[Ropeway]) {
    for ropeway in ropeways {
        let Some([start, end]) = ends_of(site, ropeway) else {
            continue;
        };
        let across = (end - start).normalize().perp();
        let height = ropeway.heights_m[0];
        let block = |width: f64, from: f64, depth: f64, color: Color, material: u8| {
            let foot = site.point(start - across * (width / 2.0), from);
            let ends = [foot, foot.moved(across * width)];
            (ends, width, depth, color, material)
        };
        let arm: Point = site.point(start - across * (ARM_M / 2.0), height - ARM_DEPTH_M);
        for (ends, width, depth, color, material) in [
            block(FOOTING_M, 0.0, 0.8, FOOTING, PLAIN),
            block(MAST_M, 0.0, height, STEEL, WEATHERED_METAL),
        ] {
            builder.beam(ends, width, depth, color, material);
        }
        let ends = [arm, arm.moved(across * ARM_M)];
        builder.beam(ends, MAST_M, ARM_DEPTH_M, YELLOW, WEATHERED_METAL);
    }
}

pub(super) fn cables(site: &Site, ropeways: &[Ropeway]) -> Vec<WireVertex> {
    let mut vertices = Vec::new();
    for ropeway in ropeways {
        let Some([start, end]) = ends_of(site, ropeway) else {
            continue;
        };
        let across = (end - start).normalize().perp() * CABLE_ASIDE_M;
        let [first, last] = ropeway.heights_m;
        let tops = [site.ground(start) + first, site.ground(end) + last];
        for aside in [across, -across] {
            let ends = [start + aside, end + aside];
            wires::line(&mut vertices, ends, tops, 0.0, CABLE_WIDTH_M / 2.0);
        }
    }
    vertices
}
