use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use earcut::Earcut;
use glam::{DVec2, DVec3};

pub const PLAIN: u8 = 0;
pub const CONCRETE: u8 = 1;
pub const SLABS: u8 = 2;
pub const COBBLES: u8 = 3;
pub const PAVERS: u8 = 4;
pub const LAMP_GLASS: u8 = 5;
pub const MASONRY: u8 = 6;
pub const GRAIN: u8 = 7;
pub const GRASS: u8 = 8;
pub const RIPPLES: u8 = 9;
pub const PLANKS: u8 = 10;
pub const PORTUGUESE_STONE: u8 = 11;
pub const MOSAIC: u8 = 12;
pub const TILED: u8 = 13;
pub const WORN: u8 = 14;
pub const BRONZE: u8 = 15;
pub const SCROLLS: u8 = 16;
pub const PINK_GRANITE: u8 = 17;
pub const SQUARE_BORDER: u8 = 18;
pub const AZULEJO: u8 = 19;
pub const DIAGONAL_GREY: u8 = 20;
pub const GROOVED: u8 = 21;
pub const ROSY_SETTS: u8 = 22;
pub const HERRINGBONE: u8 = 23;
pub const ROAD_CONCRETE: u8 = 24;
pub const ROCK: u8 = 25;
pub const FAN_SETTS: u8 = 26;
pub const ARC_MOSAIC: u8 = 27;
pub const WET_CONCRETE: u8 = 28;
pub const REFLECT_GLASS: u8 = 29;
pub const SHOP_GLASS: u8 = 30;
pub const WALL_PANEL: u8 = 31;
pub const ROAD_PAINT: u8 = 32;
pub const GRIME: u8 = 33;
pub const WEATHERED_METAL: u8 = 34;

pub type Color = [f32; 3];

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct DetailVertex {
    pub position: [f32; 3],
    pub ground: f32,
    pub normal: [i8; 4],
    pub color: [u8; 4],
    pub uv: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub at: DVec2,
    pub ground: f64,
    pub above: f64,
    pub curve: f64,
}

#[derive(Default)]
pub struct Builder {
    pub vertices: Vec<DetailVertex>,
    pub indices: Vec<u32>,
    earcut: Option<Earcut<f64>>,
}

impl Point {
    pub fn new(at: DVec2, ground: f64, above: f64) -> Self {
        let curve = -at.length_squared() / (2.0 * 6_371_000.0);
        Self {
            at,
            ground,
            above,
            curve,
        }
    }

    pub fn raised(self, by: f64) -> Self {
        Self {
            above: self.above + by,
            ..self
        }
    }

    pub fn moved(self, by: DVec2) -> Self {
        Self::new(self.at + by, self.ground, self.above)
    }

    fn solid(self) -> DVec3 {
        self.at.extend(self.ground + self.above)
    }
}

impl Builder {
    fn vertex(&mut self, point: Point, normal: DVec3, color: Color, material: u8, uv: DVec2) {
        let pack = |value: f64| (value.clamp(-1.0, 1.0) * 127.0).round() as i8;
        let shade = |value: f32| (value.clamp(0.0, 1.0).sqrt() * 255.0).round() as u8;
        self.vertices.push(DetailVertex {
            position: [
                point.at.x as f32,
                point.at.y as f32,
                (point.above + point.curve) as f32,
            ],
            ground: point.ground as f32,
            normal: [pack(normal.x), pack(normal.y), pack(normal.z), 0],
            color: [shade(color[0]), shade(color[1]), shade(color[2]), material],
            uv: [uv.x as f32, uv.y as f32],
        });
    }

    pub fn triangle(&mut self, corners: [Point; 3], color: Color, material: u8) {
        let [a, b, c] = corners.map(Point::solid);
        let normal = (b - a).cross(c - a).normalize_or_zero();
        let first = self.vertices.len() as u32;
        for corner in corners {
            let uv = if normal.z.abs() > 0.5 {
                corner.at
            } else {
                let along = DVec2::new(-normal.y, normal.x).normalize_or_zero();
                DVec2::new(corner.at.dot(along), corner.ground + corner.above)
            };
            self.vertex(corner, normal, color, material, uv);
        }
        self.indices.extend([first, first + 1, first + 2]);
    }

    pub fn quad(&mut self, [a, b, c, d]: [Point; 4], color: Color, material: u8) {
        self.triangle([a, b, c], color, material);
        self.triangle([a, c, d], color, material);
    }

    pub fn polygon(
        &mut self,
        rings: &[Vec<DVec2>],
        place: &dyn Fn(DVec2) -> Point,
        color: Color,
        material: u8,
    ) {
        let points: Vec<[f64; 2]> = rings
            .iter()
            .flatten()
            .map(|point| point.to_array())
            .collect();
        if points.len() < 3 {
            return;
        }
        for corners in self.triangulate(&points, rings).as_chunks::<3>().0 {
            let corners = corners.map(|index| place(DVec2::from_array(points[index as usize])));
            self.triangle(corners, color, material);
        }
    }

    fn triangulate(&mut self, points: &[[f64; 2]], rings: &[Vec<DVec2>]) -> Vec<u32> {
        let holes: Vec<u32> = rings
            .iter()
            .scan(0, |count, ring| {
                *count += ring.len() as u32;
                Some(*count)
            })
            .take(rings.len() - 1)
            .collect();
        let mut triangles = Vec::new();
        self.earcut
            .get_or_insert_with(Earcut::new)
            .earcut_slice(points, &holes, &mut triangles);
        triangles
    }

    pub fn prism(
        &mut self,
        base: &[DVec2],
        under: Point,
        height: [f64; 2],
        color: Color,
        material: u8,
    ) {
        let corner = |at: DVec2, above: f64| Point::new(at, under.ground, under.above + above);
        let [bottom, top] = height;
        for (index, start) in base.iter().enumerate() {
            let end = base[(index + 1) % base.len()];
            self.quad(
                [
                    corner(*start, bottom),
                    corner(end, bottom),
                    corner(end, top),
                    corner(*start, top),
                ],
                color,
                material,
            );
        }
        for index in 1..base.len().saturating_sub(1) {
            self.triangle(
                [
                    corner(base[0], top),
                    corner(base[index], top),
                    corner(base[index + 1], top),
                ],
                color,
                material,
            );
        }
    }

    pub fn beam(&mut self, ends: [Point; 2], width: f64, depth: f64, color: Color, material: u8) {
        let [start, end] = ends;
        let across = (end.at - start.at).normalize_or(DVec2::X).perp() * (width / 2.0);
        let low = [
            start.moved(across),
            end.moved(across),
            end.moved(-across),
            start.moved(-across),
        ];
        let high = low.map(|point| point.raised(depth));
        self.quad(high, color, material);
        for index in 0..4 {
            let next = (index + 1) % 4;
            self.quad(
                [low[next], low[index], high[index], high[next]],
                color,
                material,
            );
        }
    }

    pub fn skirt(
        &mut self,
        ring: &[DVec2],
        longest_m: f64,
        place: &dyn Fn(DVec2) -> Point,
        depth_m: f64,
        color: Color,
        material: u8,
    ) {
        for (index, start) in ring.iter().enumerate() {
            let end = ring[(index + 1) % ring.len()];
            let pieces = (start.distance(end) / longest_m).ceil().max(1.0) as usize;
            for piece in 0..pieces {
                let at = |share: usize| place(start.lerp(end, share as f64 / pieces as f64));
                let [a, b] = [at(piece), at(piece + 1)];
                self.quad(
                    [a.raised(-depth_m), b.raised(-depth_m), b, a],
                    color,
                    material,
                );
            }
        }
    }

    pub fn flat(
        &mut self,
        rings: &[Vec<DVec2>],
        longest_m: f64,
        place: &dyn Fn(DVec2) -> Point,
        color: Color,
        material: u8,
    ) {
        self.flat_mapped(rings, longest_m, place, &|at| at, color, material);
    }

    pub fn flat_mapped(
        &mut self,
        rings: &[Vec<DVec2>],
        longest_m: f64,
        place: &dyn Fn(DVec2) -> Point,
        uv: &dyn Fn(DVec2) -> DVec2,
        color: Color,
        material: u8,
    ) {
        let points: Vec<[f64; 2]> = rings
            .iter()
            .flatten()
            .map(|point| point.to_array())
            .collect();
        if points.len() < 3 {
            return;
        }
        let triangles = self.triangulate(&points, rings);
        let mut waiting: Vec<[DVec2; 3]> = triangles
            .as_chunks::<3>()
            .0
            .iter()
            .map(|corners| corners.map(|index| DVec2::from_array(points[index as usize])))
            .collect();
        let mut placed: HashMap<[u64; 2], u32> = HashMap::new();
        while let Some([a, b, c]) = waiting.pop() {
            let sides = [a.distance(b), b.distance(c), c.distance(a)];
            let longest = (0..3)
                .max_by(|x, y| sides[*x].total_cmp(&sides[*y]))
                .unwrap_or(0);
            if sides[longest] > longest_m {
                let [a, b, c] = [[a, b, c], [b, c, a], [c, a, b]][longest];
                let middle = (a + b) / 2.0;
                waiting.push([a, middle, c]);
                waiting.push([middle, b, c]);
                continue;
            }
            let turns_left = (b - a).perp_dot(c - a) > 0.0;
            let corners = if turns_left { [a, b, c] } else { [a, c, b] };
            for corner in corners {
                let key = corner.to_array().map(f64::to_bits);
                let index = *placed.entry(key).or_insert_with(|| {
                    self.vertex(place(corner), DVec3::Z, color, material, uv(corner));
                    self.vertices.len() as u32 - 1
                });
                self.indices.push(index);
            }
        }
    }
}

pub fn rectangle(centre: DVec2, forward: DVec2, width: f64, length: f64) -> [DVec2; 4] {
    let ahead = forward * (length / 2.0);
    let side = DVec2::new(forward.y, -forward.x) * (width / 2.0);
    [
        centre - ahead - side,
        centre - ahead + side,
        centre + ahead + side,
        centre + ahead - side,
    ]
}

pub fn ring(centre: DVec2, radius: f64, sides: usize) -> Vec<DVec2> {
    (0..sides)
        .map(|index| {
            let angle = index as f64 / sides as f64 * std::f64::consts::TAU;
            centre + DVec2::new(angle.cos(), angle.sin()) * radius
        })
        .collect()
}
