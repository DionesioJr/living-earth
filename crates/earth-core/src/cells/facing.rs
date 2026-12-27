use std::f32::consts::TAU;
use std::ops::Range;

use glam::Vec3;

use super::{Cell, interleaved};

const DIRECTIONS: u32 = 64;
const LEVEL_SINE: f32 = 0.2;
const JOINED_GAP: u32 = 96;
const CLEARANCE_M: f32 = 0.02;

#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub first: u32,
    pub count: u32,
    axis: Vec3,
    spread: f32,
    lowest: f32,
}

#[derive(Clone, Debug)]
pub struct FacingCell {
    pub cell: Cell,
    pub faces: Vec<Face>,
}

struct Triangle {
    place: u64,
    direction: u32,
    normal: Vec3,
    corners: [u32; 3],
}

fn direction_of(normal: Vec3) -> u32 {
    if normal.z > LEVEL_SINE {
        return DIRECTIONS + u32::from(normal.z > 0.99);
    }
    if normal.z < -LEVEL_SINE {
        return DIRECTIONS + 2 + u32::from(normal.z < -0.99);
    }
    let turn = normal.y.atan2(normal.x) / TAU + 0.5;
    (turn * DIRECTIONS as f32).round() as u32 % DIRECTIONS
}

impl Face {
    fn over(triangles: &[Triangle], first: u32, position: &impl Fn(u32) -> Vec3) -> Self {
        let axis = triangles
            .iter()
            .map(|triangle| triangle.normal)
            .sum::<Vec3>()
            .normalize_or_zero();
        let seen = triangles
            .iter()
            .filter(|triangle| triangle.normal != Vec3::ZERO);
        let (spread, lowest) = seen.fold((0.0_f32, f32::INFINITY), |(spread, lowest), found| {
            let nearest = found
                .corners
                .map(|corner| axis.dot(position(corner)))
                .into_iter()
                .fold(lowest, f32::min);
            (spread.max(found.normal.distance(axis)), nearest)
        });
        Self {
            first,
            count: 3 * triangles.len() as u32,
            axis,
            spread,
            lowest,
        }
    }

    pub fn is_turned_away(&self, eye: Vec3, farthest_m: f32) -> bool {
        self.lowest - self.axis.dot(eye) > self.spread * farthest_m + CLEARANCE_M
    }
}

impl FacingCell {
    pub fn whole(&self) -> Vec<Range<u32>> {
        std::iter::once(self.cell.first..self.cell.first + self.cell.count).collect()
    }

    pub fn runs_toward(&self, eye: Vec3) -> Vec<Range<u32>> {
        let middle = (self.cell.low + self.cell.high) / 2.0;
        let farthest_m = middle.distance(eye) + self.cell.low.distance(self.cell.high) / 2.0;
        let mut runs: Vec<Range<u32>> = Vec::new();
        for face in &self.faces {
            if face.is_turned_away(eye, farthest_m) {
                continue;
            }
            let end = face.first + face.count;
            match runs.last_mut() {
                Some(run) if face.first <= run.end + JOINED_GAP => run.end = end,
                _ => runs.push(face.first..end),
            }
        }
        runs
    }
}

pub fn group_facing(
    indices: &mut [u32],
    cell_m: f32,
    position: impl Fn(u32) -> Vec3,
) -> Vec<FacingCell> {
    let mut triangles: Vec<Triangle> = indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&corners| {
            let [a, b, c] = corners.map(&position);
            let middle = (a + b + c) / 3.0;
            let normal = (b - a).cross(c - a).normalize_or_zero();
            let [column, row] = [middle.x, middle.y].map(|at| (at / cell_m).floor() as i32);
            Triangle {
                place: interleaved(column, row),
                direction: direction_of(normal),
                normal,
                corners,
            }
        })
        .collect();
    triangles.sort_by_key(|triangle| (triangle.place, triangle.direction));
    for (slot, triangle) in indices.as_chunks_mut::<3>().0.iter_mut().zip(&triangles) {
        *slot = triangle.corners;
    }
    let mut first = 0;
    triangles
        .chunk_by(|a, b| a.place == b.place)
        .map(|members| {
            let start = first;
            let faces = members
                .chunk_by(|a, b| a.direction == b.direction)
                .map(|alike| {
                    let face = Face::over(alike, first, &position);
                    first += face.count;
                    face
                })
                .collect();
            let points = || {
                members
                    .iter()
                    .flat_map(|triangle| triangle.corners)
                    .map(&position)
            };
            let cell = Cell {
                first: start,
                count: first - start,
                low: points().fold(Vec3::INFINITY, Vec3::min),
                high: points().fold(Vec3::NEG_INFINITY, Vec3::max),
            };
            FacingCell { cell, faces }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn towers() -> Vec<Vec3> {
        let mut corners = Vec::new();
        for (x, y, turn) in [(12.0, 8.0, 0.0_f32), (-40.0, 31.0, 0.4), (55.0, -18.0, 1.1)] {
            let middle = Vec3::new(x, y, 6.0);
            let along = Vec3::new(turn.cos(), turn.sin(), 0.0) * 4.0;
            let across = Vec3::new(-turn.sin(), turn.cos(), 0.0) * 3.0;
            let up = Vec3::Z * 6.0;
            for (out, side, rise) in [
                (along, across, up),
                (-along, -across, up),
                (across, -along, up),
                (-across, along, up),
                (up, along, across),
                (-up, -along, across),
            ] {
                let face = middle + out;
                let [a, b, c, d] = [
                    face - side - rise,
                    face + side - rise,
                    face + side + rise,
                    face - side + rise,
                ];
                corners.extend([a, b, c, a, c, d]);
            }
        }
        corners
    }

    #[test]
    fn only_triangles_turned_away_are_left_out() {
        let corners = towers();
        let mut indices: Vec<u32> = (0..corners.len() as u32).collect();
        let cells = group_facing(&mut indices, 25.0, |index| corners[index as usize]);
        assert_eq!(cells.len(), 3);
        let mut kept = 0;
        for eye in [
            Vec3::new(0.0, 0.0, 1.7),
            Vec3::new(80.0, 60.0, 40.0),
            Vec3::new(12.0, -30.0, -2.0),
        ] {
            let runs: Vec<Range<u32>> = cells
                .iter()
                .flat_map(|cell| cell.runs_toward(eye))
                .collect();
            for (slot, triangle) in (0_u32..).zip(indices.as_chunks::<3>().0) {
                let [a, b, c] = triangle.map(|index| corners[index as usize]);
                let faces_eye = (b - a).cross(c - a).dot(eye - a) > 0.0;
                let is_drawn = runs.iter().any(|run| run.contains(&(slot * 3)));
                assert!(is_drawn || !faces_eye, "{eye} {slot}");
                kept += usize::from(is_drawn);
            }
        }
        assert!(kept < indices.len());
    }

    #[test]
    fn every_triangle_stays_once_and_inside_its_cell() {
        let corners = towers();
        let mut indices: Vec<u32> = (0..corners.len() as u32).collect();
        let cells = group_facing(&mut indices, 25.0, |index| corners[index as usize]);
        let mut next = 0;
        for FacingCell { cell, faces } in &cells {
            assert_eq!(cell.first, next);
            for face in faces {
                assert_eq!(face.first, next);
                next += face.count;
            }
            assert_eq!(next, cell.first + cell.count);
            for index in &indices[cell.first as usize..next as usize] {
                let point = corners[*index as usize];
                assert!(point.cmpge(cell.low).all() && point.cmple(cell.high).all());
            }
        }
        indices.sort_unstable();
        assert_eq!(indices, (0..corners.len() as u32).collect::<Vec<_>>());
    }
}
