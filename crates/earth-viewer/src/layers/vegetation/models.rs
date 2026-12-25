use std::f32::consts::TAU;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use earth_core::vegetation::Species;
use glam::{Vec2, Vec3, vec2, vec3};

use super::leaves::{COLUMNS, ROWS};
use super::random::Random;

const WOOD: f32 = 0.0;
const LEAF: f32 = 1.0;
const SHADOW: f32 = 2.0;
const MASS: f32 = 3.0;
const GOLDEN_ANGLE: f32 = 2.399_963;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ModelVertex {
    pub place: [f32; 4],
    pub offset: [f32; 4],
    pub normal: [f32; 4],
    pub uv: [f32; 2],
}

#[derive(Clone, Copy)]
pub enum Shape {
    Near,
    Middle,
    Dome,
    Cone,
}

#[derive(Clone)]
pub struct Part {
    pub indices: Range<u32>,
}

#[derive(Default)]
pub struct Models {
    pub vertices: Vec<ModelVertex>,
    pub indices: Vec<u32>,
}

pub struct Library {
    pub models: Models,
    parts: Vec<[Part; 4]>,
    pub shadow: Part,
}

struct Crown {
    middle: f32,
    half_height: f32,
    width: f32,
    cards: usize,
    card: f32,
    flatness: f32,
}

#[derive(Clone, Copy)]
struct Point {
    place: Vec3,
    offset: Vec3,
}

impl Crown {
    fn of(species: Species) -> Self {
        let (middle, half_height, width, cards, card, flatness) = match species {
            Species::Mango => (0.66, 0.34, 1.0, 64, 0.36, 0.0),
            Species::Oiti => (0.67, 0.33, 0.95, 60, 0.34, 0.0),
            Species::Ficus => (0.63, 0.37, 1.05, 72, 0.35, 0.0),
            Species::Flamboyant => (0.81, 0.17, 1.1, 56, 0.38, 0.7),
            Species::Mangrove => (0.66, 0.34, 0.9, 56, 0.35, 0.0),
            Species::Palm => (0.9, 0.1, 1.0, 14, 0.2, 0.0),
        };
        Self {
            middle,
            half_height,
            width,
            cards,
            card,
            flatness,
        }
    }
}

fn point(place: Vec3, offset: Vec3) -> Point {
    Point { place, offset }
}

fn cell_uv(species: Species, within: Vec2) -> Vec2 {
    let cell = vec2(
        (species as u32 % COLUMNS) as f32,
        (species as u32 / COLUMNS) as f32,
    );
    (cell + within) / vec2(COLUMNS as f32, ROWS as f32)
}

impl Models {
    fn vertex(
        &mut self,
        point: Point,
        material: f32,
        shade: f32,
        normal: Vec3,
        sway: f32,
        uv: Vec2,
    ) -> u32 {
        self.vertices.push(ModelVertex {
            place: point.place.extend(material).to_array(),
            offset: point.offset.extend(shade).to_array(),
            normal: normal.extend(sway).to_array(),
            uv: uv.to_array(),
        });
        self.vertices.len() as u32 - 1
    }

    fn quad(&mut self, [a, b, c, d]: [u32; 4]) {
        self.indices.extend([a, b, c, a, c, d]);
    }

    fn limb(&mut self, from: (Point, f32), to: (Point, f32), sides: u32) {
        let line = (to.0.place - from.0.place) * vec3(1.0, 1.0, 2.5) + to.0.offset - from.0.offset;
        let (side, other) = line.normalize_or(Vec3::Z).any_orthonormal_pair();
        let ring = |models: &mut Self, (end, radius): (Point, f32), along: f32| {
            let first = models.vertices.len() as u32;
            for turn in 0..=sides {
                let (sin, cos) = (TAU * turn as f32 / sides as f32).sin_cos();
                let out = side * cos + other * sin;
                let uv = vec2(turn as f32 / sides as f32, along);
                let shade = 0.55 + 0.45 * end.place.z.min(0.6);
                let place = point(end.place, end.offset + out * radius);
                models.vertex(place, WOOD, shade, out, end.place.z * 0.4, uv);
            }
            first
        };
        let lower = ring(self, from, from.0.place.z);
        let upper = ring(self, to, to.0.place.z);
        for turn in 0..sides {
            self.quad([
                lower + turn,
                lower + turn + 1,
                upper + turn + 1,
                upper + turn,
            ]);
        }
    }

    fn part(&mut self, build: impl FnOnce(&mut Self)) -> Part {
        let first = self.indices.len() as u32;
        build(self);
        Part {
            indices: first..self.indices.len() as u32,
        }
    }

    fn foliage(&mut self, species: Species, cards: usize, size: f32) {
        let crown = Crown::of(species);
        let mut random = Random::new(species as u64 + 101);
        for card in 0..cards {
            let height = 1.0 - 2.0 * (card as f32 + 0.5) / cards as f32;
            let ring = (1.0 - height * height).sqrt();
            let (sin, cos) = (GOLDEN_ANGLE * card as f32).sin_cos();
            let out = vec3(cos * ring, sin * ring, height);
            let depth = if card % 5 == 0 {
                random.between(0.2, 0.55)
            } else {
                random.between(0.7, 1.08)
            };
            let inset = depth * (1.0 - size * 0.45);
            let place = vec3(
                out.x * inset * crown.width,
                out.y * inset * crown.width,
                crown.middle + height * inset * (crown.half_height - 0.04),
            );
            let tilt = vec3(
                random.between(-0.7, 0.7),
                random.between(-0.7, 0.7),
                random.between(-0.3, 0.9),
            );
            let facing = (out + tilt).lerp(Vec3::Z, crown.flatness).normalize();
            let (right, up) = facing.any_orthonormal_pair();
            let (sin, cos) = random.between(0.0, TAU).sin_cos();
            let (right, up) = (right * cos + up * sin, up * cos - right * sin);
            let shade = (0.28 + 0.5 * depth * depth + 0.3 * (height * 0.5 + 0.5)).min(1.0);
            let normal = (out + vec3(0.0, 0.0, 0.35) + facing * 0.25).normalize();
            let half = size * random.between(0.8, 1.15);
            let corners =
                [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y): (f32, f32)| {
                    let corner = point(place, (right * x + up * y) * half);
                    let uv = cell_uv(species, vec2(x, y) * 0.49 + 0.5);
                    self.vertex(corner, LEAF, shade, normal, place.z, uv)
                });
            self.quad(corners);
        }
    }

    fn broadleaf(&mut self, species: Species, is_near: bool) {
        let crown = Crown::of(species);
        let fork = crown.middle - crown.half_height * 0.75;
        let sides = if is_near { 6 } else { 4 };
        let foot = point(Vec3::ZERO, Vec3::ZERO);
        let knee = point(vec3(0.0, 0.0, fork), Vec3::new(0.04, -0.03, 0.0));
        self.limb((foot, 0.075), (knee, 0.05), sides);
        let branches = if is_near { 6 } else { 3 };
        let mut random = Random::new(species as u64 + 7);
        for branch in 0..branches {
            let (sin, cos) = (GOLDEN_ANGLE * branch as f32).sin_cos();
            let reach = random.between(0.4, 0.7) * crown.width;
            let rise = crown.middle + crown.half_height * random.between(-0.2, 0.45);
            let tip = point(vec3(cos * reach, sin * reach, rise), Vec3::ZERO);
            self.limb((knee, 0.038), (tip, 0.012), sides - 2);
        }
        if species == Species::Mangrove && is_near {
            for root in 0..8 {
                let (sin, cos) = (TAU * root as f32 / 8.0 + random.between(-0.3, 0.3)).sin_cos();
                let out = vec3(cos, sin, 0.0);
                let start = point(vec3(0.0, 0.0, random.between(0.12, 0.26)), Vec3::ZERO);
                let elbow = point(vec3(0.0, 0.0, start.place.z * 0.75), out * 0.35);
                let end = point(Vec3::ZERO, out * random.between(0.45, 0.65));
                self.limb((start, 0.035), (elbow, 0.03), 3);
                self.limb((elbow, 0.03), (end, 0.022), 3);
            }
        }
        if is_near {
            self.foliage(species, crown.cards, crown.card);
        } else {
            self.foliage(species, crown.cards / 4, crown.card * 1.7);
        }
    }

    fn frond(&mut self, top: Vec3, heading: f32, rise: f32, segments: u32) {
        let (sin, cos) = heading.sin_cos();
        let (out, across) = (vec3(cos, sin, 0.0), vec3(-sin, cos, 0.0));
        let row = |models: &mut Self, along: f32| {
            let droop = rise * along - (0.5 + rise * 0.55) * along * along;
            let spine = out * along * 1.05 + Vec3::Z * droop;
            let width = 0.27 * (1.0 - 0.35 * along);
            [-1.0, 1.0].map(|side| {
                let edge = spine + across * side * width - Vec3::Z * width * 0.35;
                let uv = cell_uv(Species::Palm, vec2(along * 0.98 + 0.01, side * 0.47 + 0.5));
                let normal = (Vec3::Z + out * (along - 0.4)).normalize();
                let place = point(top, edge);
                models.vertex(place, LEAF, 0.7 + 0.3 * along, normal, 0.7 + along, uv)
            })
        };
        let mut last = row(self, 0.0);
        for segment in 1..=segments {
            let next = row(self, segment as f32 / segments as f32);
            self.quad([last[0], last[1], next[1], next[0]]);
            last = next;
        }
    }

    fn palm(&mut self, is_near: bool) {
        let (sides, joints, fronds, segments) = if is_near { (6, 6, 15, 5) } else { (4, 2, 8, 3) };
        let height = 0.9;
        let trunk = |joint: u32| {
            let along = joint as f32 / joints as f32;
            let bend = vec3(0.22 * along * along, 0.0, 0.0);
            let radius = 0.075 - 0.025 * along;
            (point(vec3(0.0, 0.0, height * along), bend), radius)
        };
        for joint in 0..joints {
            self.limb(trunk(joint), trunk(joint + 1), sides);
        }
        let top = trunk(joints).0;
        let mut random = Random::new(31);
        for frond in 0..fronds {
            let rise = 1.1 - 1.5 * frond as f32 / fronds as f32 + random.between(-0.15, 0.15);
            let first = self.vertices.len();
            self.frond(top.place, GOLDEN_ANGLE * frond as f32, rise, segments);
            for vertex in &mut self.vertices[first..] {
                vertex.offset[0] += top.offset.x;
            }
        }
        if is_near {
            for nut in 0..5 {
                let (sin, cos) = (TAU * nut as f32 / 5.0).sin_cos();
                let hang = top.offset + vec3(cos * 0.1, sin * 0.1, -0.12);
                let above = point(top.place, hang + Vec3::Z * 0.09);
                let below = point(top.place, hang - Vec3::Z * 0.07);
                let waist = point(top.place, hang);
                self.limb((below, 0.01), (waist, 0.065), 4);
                self.limb((waist, 0.065), (above, 0.01), 4);
            }
        }
    }

    fn mass(&mut self, species: Species, rings: &[(f32, f32)], sides: u32) {
        let crown = Crown::of(species);
        let mut random = Random::new(species as u64 + 57);
        let low = crown.middle - crown.half_height;
        let mut ring = |models: &mut Self, level: f32, width: f32| {
            let first = models.vertices.len() as u32;
            let mut lumps: Vec<f32> = (0..sides).map(|_| random.between(0.78, 1.18)).collect();
            lumps.push(lumps[0]);
            for (turn, lump) in lumps.into_iter().enumerate() {
                let (sin, cos) = (TAU * turn as f32 / sides as f32).sin_cos();
                let out = vec3(cos, sin, 0.0);
                let height = low + (1.0 - low) * level;
                let normal = (out + Vec3::Z * (level * 2.0 - 0.6)).normalize();
                let uv = cell_uv(
                    species,
                    vec2(0.1 + 0.8 * turn as f32 / sides as f32, 0.9 - 0.7 * level),
                );
                let place = point(vec3(cos, sin, 0.0) * width * lump * crown.width, Vec3::ZERO);
                let place = point(place.place + Vec3::Z * height, Vec3::ZERO);
                models.vertex(place, MASS, 0.5 + 0.5 * level, normal, level, uv);
            }
            first
        };
        let starts: Vec<u32> = rings
            .iter()
            .map(|&(level, width)| ring(self, level, width))
            .collect();
        for pair in starts.windows(2) {
            for turn in 0..sides {
                self.quad([
                    pair[0] + turn,
                    pair[0] + turn + 1,
                    pair[1] + turn + 1,
                    pair[1] + turn,
                ]);
            }
        }
        let tip = point(Vec3::Z, Vec3::ZERO);
        let tip = self.vertex(
            tip,
            MASS,
            1.0,
            Vec3::Z,
            1.0,
            cell_uv(species, vec2(0.5, 0.5)),
        );
        let last = starts[starts.len() - 1];
        for turn in 0..sides {
            self.indices.extend([last + turn, last + turn + 1, tip]);
        }
    }

    fn shadow(&mut self) {
        let corners =
            [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y): (f32, f32)| {
                let corner = point(Vec3::ZERO, vec3(x, y, 0.0) * 1.15);
                self.vertex(corner, SHADOW, 1.0, Vec3::Z, 0.0, vec2(x, y))
            });
        self.quad(corners);
    }
}

impl Library {
    pub fn build() -> Self {
        let mut models = Models::default();
        let parts = Species::ALL
            .into_iter()
            .map(|species| {
                let detailed = |models: &mut Models, is_near| {
                    models.part(|models| match species {
                        Species::Palm => models.palm(is_near),
                        _ => models.broadleaf(species, is_near),
                    })
                };
                let near = detailed(&mut models, true);
                let middle = detailed(&mut models, false);
                let dome = models.part(|models| {
                    models.mass(species, &[(0.0, 0.6), (0.6, 1.0)], 5);
                });
                let cone = models.part(|models| models.mass(species, &[(0.2, 1.0)], 4));
                [near, middle, dome, cone]
            })
            .collect();
        let shadow = models.part(Models::shadow);
        Self {
            models,
            parts,
            shadow,
        }
    }

    pub fn part(&self, species: Species, shape: Shape) -> &Part {
        &self.parts[species as usize][shape as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangles(part: &Part) -> u32 {
        (part.indices.end - part.indices.start) / 3
    }

    #[test]
    fn detail_costs_less_with_distance() {
        let library = Library::build();
        for species in Species::ALL {
            let [near, middle, dome, cone] = [Shape::Near, Shape::Middle, Shape::Dome, Shape::Cone]
                .map(|shape| triangles(library.part(species, shape)));
            assert!(near <= 400, "{species:?}: {near}");
            assert!(middle * 2 < near && dome <= 20 && cone <= 10);
            assert!(dome < middle);
        }
    }

    #[test]
    fn models_stay_within_their_height_and_crown() {
        for vertex in Library::build().models.vertices {
            let [x, y, z, _] = vertex.place;
            assert!((0.0..=1.0).contains(&z), "{z}");
            let [dx, dy, _, _] = vertex.offset;
            assert!(Vec2::new(x + dx, y + dy).length() < 2.0);
        }
    }
}
