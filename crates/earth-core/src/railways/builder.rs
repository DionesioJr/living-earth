use bytemuck::{Pod, Zeroable};
use earcut::Earcut;
use glam::{DVec2, DVec3};

use super::Spot;
use crate::geodesy::{EnuFrame, Geodetic};

pub const PLAIN: u8 = 0;
pub const CONCRETE: u8 = 1;
pub const GRAVEL: u8 = 2;
pub const STRIP: u8 = 3;
pub const STEEL: u8 = 4;
pub const SLEEPER: u8 = 5;
pub const MASONRY: u8 = 6;
pub const LAMP: u8 = 7;
pub const PAVING: u8 = 8;
pub const GLASS: u8 = 9;

pub const ALWAYS: u8 = 0;
pub const NEAR: u8 = 1;
pub const FAR: u8 = 2;

const EARTH_RADIUS_M: f64 = 6_371_000.0;

pub type Color = [f32; 3];

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct RailVertex {
    pub position: [f32; 3],
    pub ground: f32,
    pub normal: [i8; 4],
    pub color: [u8; 4],
    pub uv: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub at: DVec2,
    pub ground: f64,
    pub lift: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub color: Color,
    pub material: u8,
    pub class: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct Corner {
    pub at: DVec2,
    pub ground: f64,
    pub above: f64,
}

pub struct Site<'a> {
    frame: EnuFrame,
    ground_m: &'a dyn Fn(f64, f64) -> f64,
    spans: Vec<[f64; 2]>,
}

#[derive(Default)]
pub struct Builder {
    pub vertices: Vec<RailVertex>,
    pub indices: Vec<u32>,
    earcut: Earcut<f64>,
}

impl Node {
    pub fn corner(self, height: f64) -> Corner {
        Corner {
            at: self.at,
            ground: self.ground,
            above: self.lift + height,
        }
    }

    pub fn moved(self, by: DVec2) -> Self {
        Self {
            at: self.at + by,
            ..self
        }
    }

    pub fn towards(self, other: Self, share: f64) -> Self {
        Self {
            at: self.at.lerp(other.at, share),
            ground: self.ground + (other.ground - self.ground) * share,
            lift: self.lift + (other.lift - self.lift) * share,
        }
    }
}

impl Paint {
    pub const fn new(color: Color, material: u8) -> Self {
        Self {
            color,
            material,
            class: ALWAYS,
        }
    }

    pub const fn of(self, class: u8) -> Self {
        Self { class, ..self }
    }
}

impl<'a> Site<'a> {
    pub fn new(frame: EnuFrame, spans: &[[f64; 4]], ground_m: &'a dyn Fn(f64, f64) -> f64) -> Self {
        Self {
            frame,
            ground_m,
            spans: spans
                .iter()
                .map(|[west, south, east, north]| {
                    [ground_m(*south, *west), ground_m(*north, *east)]
                })
                .collect(),
        }
    }

    pub fn flat(&self, longitude: f64, latitude: f64) -> DVec2 {
        let position = Geodetic::new(latitude, longitude, 0.0).to_ecef();
        self.frame.from_ecef(position).truncate()
    }

    pub fn ground(&self, at: DVec2) -> f64 {
        let place = Geodetic::from_ecef(self.frame.to_ecef(at.extend(0.0)));
        (self.ground_m)(place.latitude_deg, place.longitude_deg)
    }

    pub fn node(&self, [longitude, latitude, lift, span, share]: Spot) -> Node {
        let at = self.flat(longitude, latitude);
        let ground = match self.spans.get(span as usize).filter(|_| span >= 0.0) {
            Some([start, end]) => start + (end - start) * share,
            None => (self.ground_m)(latitude, longitude),
        };
        Node { at, ground, lift }
    }

    pub fn nodes(&self, spots: &[Spot]) -> Vec<Node> {
        let mut nodes: Vec<Node> = Vec::with_capacity(spots.len());
        for spot in spots {
            let node = self.node(*spot);
            if nodes
                .last()
                .is_none_or(|last| last.at.distance(node.at) > 0.05)
            {
                nodes.push(node);
            }
        }
        nodes
    }
}

pub fn lefts(path: &[Node]) -> Vec<DVec2> {
    let along = |index: usize| {
        (path[index + 1].at - path[index].at)
            .normalize_or(DVec2::X)
            .perp()
    };
    (0..path.len())
        .map(|index| {
            let before = along(index.saturating_sub(1).min(path.len() - 2));
            let after = along(index.min(path.len() - 2));
            let middle = (before + after).normalize_or(after);
            middle / middle.dot(after).max(0.5)
        })
        .collect()
}

pub fn rectangle(centre: DVec2, forward: DVec2, width: f64, length: f64) -> [DVec2; 4] {
    let ahead = forward * (length / 2.0);
    let side = forward.perp() * (width / 2.0);
    [
        centre - ahead - side,
        centre + ahead - side,
        centre + ahead + side,
        centre - ahead + side,
    ]
}

impl Corner {
    fn solid(self) -> DVec3 {
        self.at.extend(self.ground + self.above)
    }
}

impl Builder {
    fn vertex(&mut self, corner: Corner, normal: DVec3, paint: Paint, uv: DVec2) {
        let pack = |value: f64| (value.clamp(-1.0, 1.0) * 127.0).round() as i8;
        let shade = |value: f32| (value.clamp(0.0, 1.0).sqrt() * 255.0).round() as u8;
        let curve = -corner.at.length_squared() / (2.0 * EARTH_RADIUS_M);
        self.vertices.push(RailVertex {
            position: [
                corner.at.x as f32,
                corner.at.y as f32,
                (corner.above + curve) as f32,
            ],
            ground: corner.ground as f32,
            normal: [
                pack(normal.x),
                pack(normal.y),
                pack(normal.z),
                paint.class as i8,
            ],
            color: [
                shade(paint.color[0]),
                shade(paint.color[1]),
                shade(paint.color[2]),
                paint.material,
            ],
            uv: [uv.x as f32, uv.y as f32],
        });
    }

    pub fn quad_mapped(&mut self, corners: [Corner; 4], uv: [DVec2; 4], paint: Paint) {
        let [a, b, c, d] = corners.map(Corner::solid);
        let normal = (c - a).cross(d - b).normalize_or_zero();
        let first = self.vertices.len() as u32;
        for (corner, uv) in corners.into_iter().zip(uv) {
            self.vertex(corner, normal, paint, uv);
        }
        self.indices
            .extend([0, 1, 2, 0, 2, 3].map(|offset| first + offset));
    }

    pub fn quad(&mut self, corners: [Corner; 4], paint: Paint) {
        let [a, b, c, _] = corners.map(Corner::solid);
        let normal = (b - a).cross(c - a).normalize_or_zero();
        let uv = corners.map(|corner| {
            if normal.z.abs() > 0.5 {
                corner.at
            } else {
                let along = DVec2::new(-normal.y, normal.x).normalize_or_zero();
                DVec2::new(corner.at.dot(along), corner.ground + corner.above)
            }
        });
        self.quad_mapped(corners, uv, paint);
    }

    pub fn sweep(&mut self, path: &[Node], profile: &[(f64, f64)], paint: Paint) {
        if path.len() < 2 {
            return;
        }
        let lefts = lefts(path);
        let mut along = 0.0;
        for index in 0..path.len() - 1 {
            let length = path[index].at.distance(path[index + 1].at);
            for side in profile.windows(2) {
                let corner = |node: usize, (lateral, height): (f64, f64)| {
                    path[node].moved(lefts[node] * lateral).corner(height)
                };
                self.quad_mapped(
                    [
                        corner(index, side[0]),
                        corner(index + 1, side[0]),
                        corner(index + 1, side[1]),
                        corner(index, side[1]),
                    ],
                    [
                        DVec2::new(side[0].0, along),
                        DVec2::new(side[0].0, along + length),
                        DVec2::new(side[1].0, along + length),
                        DVec2::new(side[1].0, along),
                    ],
                    paint,
                );
            }
            along += length;
        }
    }

    pub fn block(&mut self, base: [DVec2; 4], under: Node, [bottom, top]: [f64; 2], paint: Paint) {
        let corner = |at: DVec2, height: f64| Node { at, ..under }.corner(height);
        for (index, start) in base.iter().enumerate() {
            let end = base[(index + 1) % base.len()];
            self.quad(
                [
                    corner(*start, bottom),
                    corner(end, bottom),
                    corner(end, top),
                    corner(*start, top),
                ],
                paint,
            );
        }
        self.quad(base.map(|at| corner(at, top)), paint);
    }

    pub fn cap(&mut self, ring: &[Node], height: f64, paint: Paint) {
        if ring.len() < 3 {
            return;
        }
        let points: Vec<[f64; 2]> = ring.iter().map(|node| node.at.to_array()).collect();
        let mut triangles: Vec<u32> = Vec::new();
        self.earcut.earcut_slice(&points, &[], &mut triangles);
        let first = self.vertices.len() as u32;
        for node in ring {
            self.vertex(node.corner(height), DVec3::Z, paint, node.at);
        }
        self.indices
            .extend(triangles.into_iter().map(|index| first + index));
    }

    pub fn walls(&mut self, ring: &[Node], [bottom, top]: [f64; 2], paint: Paint) {
        for (index, start) in ring.iter().enumerate() {
            let end = ring[(index + 1) % ring.len()];
            self.quad(
                [
                    start.corner(bottom),
                    end.corner(bottom),
                    end.corner(top),
                    start.corner(top),
                ],
                paint,
            );
        }
    }
}
