use std::collections::HashMap;
use std::collections::hash_map::Entry;

use glam::Vec3;

use super::super::{BuildingMesh, BuildingVertex, FacadeKind};
use super::walls::{Reader, ReliefWall};

const ROOF_ROLE: u16 = 7;
const CLAY_FINISH: u16 = 0;
const SLAB_FINISH: u16 = 2;
const LEVEL: i8 = 120;
const SAME_PLACE_M: f32 = 0.35;
const CELL_M: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Covering {
    Clay,
    Fibre,
    Flat,
}

#[derive(Clone, Copy, Debug)]
pub struct Corner {
    pub point: Vec3,
    pub above: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Owner {
    pub kind: u32,
    pub height_m: f32,
    pub id: u32,
}

#[derive(Clone, Debug)]
pub struct Roof {
    pub covering: Covering,
    pub normal: Vec3,
    pub up: Vec3,
    pub color: [u8; 4],
    pub corners: Vec<Corner>,
    pub edges: Vec<[u16; 2]>,
    pub triangles: Vec<[u16; 3]>,
    pub owner: Option<Owner>,
    pub walled: Vec<bool>,
}

impl Roof {
    pub fn centre(&self) -> Vec3 {
        self.corners.iter().map(|corner| corner.point).sum::<Vec3>() / self.corners.len() as f32
    }

    pub fn bytes(&self) -> u64 {
        (size_of::<Self>()
            + self.corners.len() * size_of::<Corner>()
            + self.edges.len() * 5
            + self.triangles.len() * 6) as u64
    }
}

fn covering_of(vertex: &BuildingVertex) -> Option<Covering> {
    if vertex.has_known_height < 0 {
        return None;
    }
    let code = vertex.facade[3];
    let is_house = code & 7 == FacadeKind::House as u16 && (code >> 3) & 7 == ROOF_ROLE;
    if is_house {
        return match (code >> 6) & 3 {
            CLAY_FINISH => Some(Covering::Clay),
            SLAB_FINISH => Some(Covering::Flat),
            _ => Some(Covering::Fibre),
        };
    }
    if vertex.facade != [0; 4] {
        return None;
    }
    if vertex.normal[2] >= LEVEL {
        return Some(Covering::Flat);
    }
    let [red, green, ..] = vertex.color;
    let is_red = vertex.color[3] > 0 && u16::from(red) > u16::from(green) * 4 / 3;
    (vertex.normal[2] > 0 && is_red).then_some(Covering::Clay)
}

fn root(parents: &mut HashMap<u32, u32>, index: u32) -> u32 {
    let parent = *parents.entry(index).or_insert(index);
    if parent == index {
        return index;
    }
    let found = root(parents, parent);
    parents.insert(index, found);
    found
}

fn cell(point: Vec3) -> [i32; 3] {
    (point / CELL_M)
        .floor()
        .to_array()
        .map(|value| value as i32)
}

struct Tops<'a> {
    walls: &'a [ReliefWall],
    cells: HashMap<[i32; 3], Vec<(usize, Vec3)>>,
}

impl<'a> Tops<'a> {
    fn of(walls: &'a [ReliefWall]) -> Self {
        let mut cells: HashMap<[i32; 3], Vec<(usize, Vec3)>> = HashMap::new();
        for (index, wall) in walls.iter().enumerate().filter(|(_, wall)| !wall.is_gable) {
            for (along, top) in [(wall.span[0], wall.tops[0]), (wall.span[1], wall.tops[1])] {
                let point = wall.point(along, top, 0.0);
                cells.entry(cell(point)).or_default().push((index, point));
            }
        }
        Self { walls, cells }
    }

    fn near(&self, point: Vec3) -> impl Iterator<Item = (&ReliefWall, f32)> {
        let [x, y, z] = cell(point);
        let around = (-1..=1).flat_map(move |a| {
            (-1..=1).flat_map(move |b| (-1..=1).map(move |c| [x + a, y + b, z + c]))
        });
        around
            .filter_map(|key| self.cells.get(&key))
            .flatten()
            .filter_map(move |(index, top)| {
                let wall = &self.walls[*index];
                let apart = *top - point;
                let rise = apart.dot(wall.up);
                ((apart - wall.up * rise).length() < SAME_PLACE_M).then_some((wall, rise))
            })
    }
}

impl Reader<'_> {
    pub(super) fn roofs(&self, walls: &[ReliefWall]) -> Vec<Roof> {
        let mesh: &BuildingMesh = self.mesh;
        let faces: Vec<([u32; 3], Covering)> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|triangle| {
                let vertex = &mesh.vertices[triangle[0] as usize];
                Some((*triangle, covering_of(vertex)?))
            })
            .collect();
        let mut parents = HashMap::new();
        for ([a, b, c], _) in &faces {
            for other in [*b, *c] {
                let [first, second] = [root(&mut parents, *a), root(&mut parents, other)];
                parents.insert(second, first);
            }
        }
        let mut grouped: HashMap<u32, Vec<usize>> = HashMap::new();
        for (index, ([a, ..], _)) in faces.iter().enumerate() {
            grouped
                .entry(root(&mut parents, *a))
                .or_default()
                .push(index);
        }
        let mut groups: Vec<_> = grouped.into_iter().collect();
        groups.sort_unstable_by_key(|(first, _)| *first);
        let tops = Tops::of(walls);
        groups
            .into_iter()
            .filter_map(|(_, members)| self.roof(&faces, &members, &tops))
            .collect()
    }

    fn roof(&self, faces: &[([u32; 3], Covering)], members: &[usize], tops: &Tops) -> Option<Roof> {
        let mut local: HashMap<u32, u16> = HashMap::new();
        let mut corners = Vec::new();
        let mut triangles = Vec::new();
        let mut used: HashMap<[u16; 2], u32> = HashMap::new();
        for member in members {
            let mut triangle = [0_u16; 3];
            for (slot, index) in triangle.iter_mut().zip(faces[*member].0) {
                *slot = match local.entry(index) {
                    Entry::Occupied(found) => *found.get(),
                    Entry::Vacant(free) => {
                        let vertex = &self.mesh.vertices[index as usize];
                        corners.push(Corner {
                            point: self.position(vertex),
                            above: self.above(vertex),
                        });
                        *free.insert(u16::try_from(corners.len() - 1).ok()?)
                    }
                };
            }
            for side in 0..3 {
                let mut edge = [triangle[side], triangle[(side + 1) % 3]];
                edge.sort_unstable();
                *used.entry(edge).or_default() += 1;
            }
            triangles.push(triangle);
        }
        let mut edges: Vec<[u16; 2]> = used
            .into_iter()
            .filter(|(_, count)| *count == 1)
            .map(|(edge, _)| edge)
            .collect();
        edges.sort_unstable();
        let first = &self.mesh.vertices[faces[members[0]].0[0] as usize];
        let normal = (self.axes[0] * f32::from(first.normal[0])
            + self.axes[1] * f32::from(first.normal[1])
            + self.axes[2] * f32::from(first.normal[2]))
        .try_normalize()?;
        let walled = edges
            .iter()
            .map(|edge| {
                edge.iter().all(|end| {
                    tops.near(corners[usize::from(*end)].point)
                        .any(|(_, rise)| rise > 0.25)
                })
            })
            .collect();
        let owner = corners
            .iter()
            .flat_map(|corner| tops.near(corner.point))
            .filter(|(_, rise)| rise.abs() < 1.6)
            .map(|(wall, _)| Owner {
                kind: wall.kind(),
                height_m: wall.height_m(),
                id: wall.id,
            })
            .next();
        Some(Roof {
            covering: faces[members[0]].1,
            normal,
            up: self.axes[2],
            color: first.color,
            corners,
            edges,
            triangles,
            owner,
            walled,
        })
    }
}
