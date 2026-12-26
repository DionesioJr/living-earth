use glam::Vec3;

use super::emit::{Emitter, Look};
use super::plan::{METAL, Paint, SMOOTH, TILES, TIMBER, WOOD, linear};
use super::surfaces::{Corner, Covering, Roof};
use super::walls::{chance, hashed};

const OVERHANG_M: f32 = 0.38;
const RAKE_M: f32 = 0.12;
const SOFFIT_DROP_M: f32 = 0.07;
const RAFTER_EVERY_M: f32 = 0.6;
const TILE_EVERY_M: f32 = 0.22;
const CLAY: [u8; 4] = [150, 76, 50, 255];
const FIBRE: [u8; 4] = [150, 150, 146, 255];
const GUTTER: Paint = Paint::Linear([0.42, 0.43, 0.44]);
const SOFFIT: Paint = Paint::Linear([0.30, 0.20, 0.12]);

struct Edge {
    from: Vec3,
    along: Vec3,
    length: f32,
    outward: Vec3,
    drop: Vec3,
    ground: f32,
}

fn roof_paint(roof: &Roof) -> [f32; 3] {
    let [red, green, blue, alpha] = roof.color;
    let fallback = if roof.covering == Covering::Clay {
        CLAY
    } else {
        FIBRE
    };
    let [red, green, blue, _] = if alpha > 0 {
        [red, green, blue, alpha]
    } else {
        fallback
    };
    linear([red, green, blue])
}

fn edge(roof: &Roof, [a, b]: [Corner; 2], centre: Vec3) -> Option<Edge> {
    let span = b.point - a.point;
    let length = span.length();
    let along = span.try_normalize()?;
    let mut outward = roof.up.cross(along).try_normalize()?;
    if outward.dot(a.point - centre) < 0.0 {
        outward = -outward;
    }
    let climb = roof.normal.dot(roof.up).max(0.2);
    let slope = (roof.normal - roof.up * climb).length() / climb;
    Some(Edge {
        from: a.point,
        along,
        length,
        outward,
        drop: -roof.up * slope,
        ground: a.above,
    })
}

pub(super) fn lay_out(emitter: &mut Emitter, roof: &Roof, offset: Vec3, is_close: bool) {
    if roof.covering == Covering::Flat {
        return;
    }
    let centre = roof.centre();
    let lowest = roof
        .corners
        .iter()
        .map(|corner| corner.above)
        .fold(f32::INFINITY, f32::min);
    let seed = hashed(roof.owner.map_or(0, |owner| owner.id));
    let color = roof_paint(roof);
    let mut has_pipe = false;
    for (pair, walled) in roof.edges.iter().zip(&roof.walled) {
        if *walled {
            continue;
        }
        let ends = pair.map(|end| roof.corners[usize::from(end)]);
        let rise = (ends[1].point - ends[0].point).dot(roof.up);
        let Some(edge) = edge(roof, ends, centre) else {
            continue;
        };
        if edge.length < 0.8 {
            continue;
        }
        if rise.abs() > 0.08 {
            rake(emitter, roof, &edge, offset, color);
        } else if ends[0].above < lowest + 0.15 {
            eave(emitter, roof, &edge, offset, color, is_close);
            if !has_pipe && chance(seed, 301) < 0.8 {
                downpipe(emitter, roof, &edge, offset);
                has_pipe = true;
            }
        }
    }
}

fn eave(
    emitter: &mut Emitter,
    roof: &Roof,
    edge: &Edge,
    offset: Vec3,
    color: [f32; 3],
    is_close: bool,
) {
    let up = roof.up;
    let start = edge.from + offset;
    let end = start + edge.along * edge.length;
    let reach = (edge.outward + edge.drop) * OVERHANG_M;
    let tiles = Look::new(TILES, Paint::Linear(color)).casting();
    let lift = up * 0.015;
    emitter.quad(
        [
            start + lift,
            end + lift,
            end + reach + lift,
            start + reach + lift,
        ],
        roof.normal,
        &tiles,
    );
    let under = -up * SOFFIT_DROP_M;
    emitter.quad(
        [
            start + under,
            end + under,
            end + reach + under,
            start + reach + under,
        ],
        -roof.normal,
        &Look::new(WOOD, SOFFIT),
    );
    let lip = Paint::Linear(color.map(|channel| channel * 0.62));
    emitter.quad(
        [
            start + reach + under,
            end + reach + under,
            end + reach + lift,
            start + reach + lift,
        ],
        edge.outward,
        &Look::new(SMOOTH, lip).sized(SOFFIT_DROP_M),
    );
    let gutter = start + reach + under - up * 0.09 + edge.outward * 0.055;
    emitter.block(
        gutter + edge.along * (edge.length / 2.0),
        [
            edge.along * (edge.length / 2.0),
            edge.outward * 0.055,
            up * 0.055,
        ],
        &Look::new(METAL, GUTTER).casting().sized(0.11),
    );
    if !is_close {
        return;
    }
    let mut at = 0.2;
    while at < edge.length - 0.1 {
        let middle = start + edge.along * at + reach * 0.5 + under - up * 0.045;
        emitter.block(
            middle,
            [edge.along * 0.03, reach * 0.5, up * 0.045],
            &Look::new(WOOD, TIMBER).sized(0.06),
        );
        at += RAFTER_EVERY_M;
    }
    if roof.covering != Covering::Clay {
        return;
    }
    let mut at = TILE_EVERY_M * 0.5;
    while at < edge.length - 0.05 {
        let tip = start + edge.along * at + reach + edge.outward * 0.02 + lift;
        emitter.block(
            tip,
            [edge.along * 0.06, edge.outward * 0.045, up * 0.028],
            &Look::new(SMOOTH, Paint::Linear(color)).sized(0.07),
        );
        at += TILE_EVERY_M;
    }
}

fn rake(emitter: &mut Emitter, roof: &Roof, edge: &Edge, offset: Vec3, color: [f32; 3]) {
    let start = edge.from + offset;
    let end = start + edge.along * edge.length;
    let out = edge.outward * RAKE_M;
    let lift = roof.up * 0.02;
    let under = -roof.up * 0.08;
    emitter.quad(
        [
            start + lift,
            end + lift,
            end + out + lift,
            start + out + lift,
        ],
        roof.normal,
        &Look::new(TILES, Paint::Linear(color)),
    );
    emitter.quad(
        [
            start + out + under,
            end + out + under,
            end + out + lift,
            start + out + lift,
        ],
        edge.outward,
        &Look::new(SMOOTH, Paint::Linear(color.map(|channel| channel * 0.7))).sized(0.1),
    );
}

fn downpipe(emitter: &mut Emitter, roof: &Roof, edge: &Edge, offset: Vec3) {
    let up = roof.up;
    let height = (edge.ground - SOFFIT_DROP_M - 0.1).max(0.5);
    let top = edge.from + offset + edge.along * 0.14 + edge.outward * 0.07;
    emitter.block(
        top - up * (SOFFIT_DROP_M + 0.1 + height / 2.0),
        [edge.along * 0.04, edge.outward * 0.04, up * (height / 2.0)],
        &Look::new(METAL, GUTTER).casting().sized(0.08),
    );
}
