use glam::{DVec3, Vec3};

use super::super::{BuildingMesh, BuildingVertex};
use super::surfaces::Roof;

#[derive(Clone, Copy, Debug)]
pub struct ReliefWall {
    pub(super) origin: Vec3,
    pub(super) along_axis: Vec3,
    pub(super) up: Vec3,
    pub(super) normal: Vec3,
    pub(super) span: [f32; 2],
    pub(super) bottom: f32,
    pub(super) tops: [f32; 2],
    pub(super) is_gable: bool,
    pub(super) facade: [u16; 3],
    pub(super) id: u32,
    pub(super) color: [u8; 4],
}

pub struct WallSet {
    pub center: DVec3,
    pub walls: Vec<ReliefWall>,
    pub roofs: Vec<Roof>,
}

impl ReliefWall {
    pub(super) fn kind(&self) -> u32 {
        u32::from(self.facade[2] & 7)
    }

    pub(super) fn data(&self) -> u32 {
        u32::from(self.facade[2])
    }

    pub(super) fn length_m(&self) -> f32 {
        f32::from(self.facade[0]) * 0.1
    }

    pub(super) fn height_m(&self) -> f32 {
        f32::from(self.facade[1]) * 0.1
    }

    pub(super) fn point(&self, along: f32, above: f32, depth: f32) -> Vec3 {
        self.origin + self.along_axis * (along - self.span[0]) + self.up * above
            - self.normal * depth
    }

    pub(super) fn distance(&self, offset: Vec3) -> f32 {
        let start = self.origin + offset;
        let along = (-start)
            .dot(self.along_axis)
            .clamp(0.0, self.span[1] - self.span[0]);
        let highest = if self.is_gable {
            self.tops[1]
        } else {
            self.tops[0].max(self.tops[1])
        };
        let above = (-start)
            .dot(self.up)
            .clamp(self.bottom, highest.max(self.bottom));
        (start + self.along_axis * along + self.up * above).length()
    }
}

pub(super) fn hashed(value: u32) -> u32 {
    let state = value.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

pub(super) fn chance(key: u32, salt: u32) -> f32 {
    hashed(key ^ hashed(salt)) as f32 / 4_294_967_295.0
}

pub(super) struct Reader<'a> {
    pub mesh: &'a BuildingMesh,
    pub axes: [Vec3; 3],
}

impl Reader<'_> {
    pub(super) fn position(&self, vertex: &BuildingVertex) -> Vec3 {
        let [x, y, z] = vertex
            .position
            .map(|value| f32::from(value) / f32::from(i16::MAX));
        let reach = self.mesh.reach.as_vec3();
        self.axes[0] * (x * reach.x) + self.axes[1] * (y * reach.y) + self.axes[2] * (z * reach.z)
    }

    pub(super) fn above(&self, vertex: &BuildingVertex) -> f32 {
        f32::from(vertex.above_ground) / f32::from(i16::MAX) * self.mesh.reach.z as f32
    }

    fn wall(&self, corners: &[u32]) -> Option<ReliefWall> {
        let vertices: Vec<&BuildingVertex> = corners
            .iter()
            .map(|index| &self.mesh.vertices[*index as usize])
            .collect();
        let first = vertices[0];
        let [_, length, height, code] = first.facade;
        if code & 7 == 0 || length == 0 || first.normal[2] != 0 || first.has_known_height < 0 {
            return None;
        }
        let normal = (self.axes[0] * f32::from(first.normal[0])
            + self.axes[1] * f32::from(first.normal[1]))
        .try_normalize()?;
        let up = self.axes[2];
        let turned =
            [first.normal[0], first.normal[1]].map(|value| (i32::from(value) + 128) as u32);
        let id = hashed(
            u32::from(length)
                ^ hashed(turned[0].wrapping_mul(257).wrapping_add(turned[1]))
                ^ (u32::from(code) << 16),
        );
        let start = self.position(first) - up * self.above(first);
        let mut wall = ReliefWall {
            origin: start,
            along_axis: up.cross(normal),
            up,
            normal,
            span: [0.0; 2],
            bottom: self.above(first),
            tops: [0.0; 2],
            is_gable: vertices.len() == 3,
            facade: [length, height, code],
            id,
            color: first.color,
        };
        if wall.is_gable {
            let points: Vec<(Vec3, f32)> = vertices
                .iter()
                .map(|vertex| (self.position(vertex), self.above(vertex)))
                .collect();
            let base = points[0].0 - up * points[0].1;
            let end = points[1].0 - up * points[1].1;
            let apex = points[2].0 - up * points[2].1;
            wall.along_axis = (end - base).try_normalize()?;
            wall.origin = base;
            wall.span = [0.0, base.distance(end)];
            wall.bottom = points[0].1;
            wall.tops = [(apex - base).dot(wall.along_axis), points[2].1];
            return Some(wall);
        }
        let second = vertices[1];
        wall.along_axis =
            (self.position(second) - up * self.above(second) - start).try_normalize()?;
        wall.span = [first.facade[0], second.facade[0]].map(|value| f32::from(value) * 0.1);
        let width = (self.position(second) - self.position(first)).length();
        if wall.span[1] - wall.span[0] < 0.05 {
            wall.span[1] = wall.span[0] + width;
        }
        wall.tops = [self.above(vertices[3]), self.above(vertices[2])];
        Some(wall)
    }
}

impl WallSet {
    pub fn of(mesh: &BuildingMesh) -> Self {
        let reader = Reader {
            mesh,
            axes: mesh.axes.map(|axis| axis.as_vec3()),
        };
        let mut walls = Vec::new();
        let mut rest = mesh.indices.as_slice();
        while rest.len() >= 3 {
            let is_quad = rest.len() >= 6
                && rest[3] == rest[0]
                && rest[4] == rest[2]
                && rest[1] == rest[0] + 1
                && rest[2] == rest[0] + 2
                && rest[5] == rest[0] + 3;
            if is_quad {
                walls.extend(reader.wall(&[rest[0], rest[1], rest[2], rest[5]]));
                rest = &rest[6..];
            } else {
                walls.extend(reader.wall(&rest[..3]));
                rest = &rest[3..];
            }
        }
        Self {
            center: mesh.center,
            roofs: reader.roofs(&walls),
            walls,
        }
    }

    pub fn bytes(&self) -> u64 {
        (self.walls.len() * size_of::<ReliefWall>()) as u64
            + self.roofs.iter().map(Roof::bytes).sum::<u64>()
    }
}
