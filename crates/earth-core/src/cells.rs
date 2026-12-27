mod facing;

use std::ops::Range;

use glam::Vec3;

pub use facing::{Face, FacingCell, group_facing};

pub const CELL_M: f32 = 150.0;
const JOINED_GAP: u32 = 1_536;

#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub first: u32,
    pub count: u32,
    pub low: Vec3,
    pub high: Vec3,
}

pub fn group(
    indices: &mut [u32],
    first: u32,
    plane: [Vec3; 2],
    position: impl Fn(u32) -> Vec3,
) -> Vec<Cell> {
    let mut triangles: Vec<(u64, [u32; 3])> = indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&corners| {
            let points = corners.map(&position);
            let middle = points.into_iter().sum::<Vec3>() / 3.0;
            let [column, row] = plane.map(|axis| (middle.dot(axis) / CELL_M).floor() as i32);
            (interleaved(column, row), corners)
        })
        .collect();
    triangles.sort_by_key(|(key, _)| *key);
    let mut cells: Vec<Cell> = Vec::new();
    let mut last_key = None;
    let slots = indices.as_chunks_mut::<3>().0;
    for (slot, (key, corners)) in slots.iter_mut().zip(triangles) {
        *slot = corners;
        if last_key != Some(key) {
            last_key = Some(key);
            let start = cells.last().map_or(first, |cell| cell.first + cell.count);
            cells.push(Cell {
                first: start,
                count: 0,
                low: Vec3::INFINITY,
                high: Vec3::NEG_INFINITY,
            });
        }
        if let Some(cell) = cells.last_mut() {
            cell.count += 3;
            for point in corners.map(&position) {
                cell.low = cell.low.min(point);
                cell.high = cell.high.max(point);
            }
        }
    }
    cells
}

pub fn whole(indices: &[u32], first: u32, position: impl Fn(u32) -> Vec3) -> Option<Cell> {
    (!indices.is_empty()).then(|| {
        let (low, high) = indices.iter().map(|index| position(*index)).fold(
            (Vec3::INFINITY, Vec3::NEG_INFINITY),
            |(low, high), point| (low.min(point), high.max(point)),
        );
        Cell {
            first,
            count: indices.len() as u32,
            low,
            high,
        }
    })
}

pub fn runs(cells: &[Cell], drawn: impl Fn(&Cell) -> u32) -> Vec<Range<u32>> {
    let mut runs: Vec<Range<u32>> = Vec::new();
    for (cell, count) in cells.iter().map(|cell| (cell, drawn(cell))) {
        if count == 0 {
            continue;
        }
        let end = cell.first + count;
        match runs.last_mut() {
            Some(run) if cell.first <= run.end + JOINED_GAP => run.end = end,
            _ => runs.push(cell.first..end),
        }
    }
    runs
}

fn interleaved(column: i32, row: i32) -> u64 {
    let spread = |value: i32| {
        let mut bits = u64::from((value as u32) ^ 0x8000_0000);
        bits = (bits | (bits << 16)) & 0x0000_ffff_0000_ffff;
        bits = (bits | (bits << 8)) & 0x00ff_00ff_00ff_00ff;
        bits = (bits | (bits << 4)) & 0x0f0f_0f0f_0f0f_0f0f;
        bits = (bits | (bits << 2)) & 0x3333_3333_3333_3333;
        (bits | (bits << 1)) & 0x5555_5555_5555_5555
    };
    spread(column) | (spread(row) << 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle_at(x: f32, y: f32) -> [Vec3; 3] {
        [
            Vec3::new(x, y, 0.0),
            Vec3::new(x + 1.0, y, 0.0),
            Vec3::new(x, y + 1.0, 5.0),
        ]
    }

    #[test]
    fn every_triangle_stays_and_falls_inside_its_cell() {
        let corners: Vec<Vec3> = [(10.0, 10.0), (900.0, -40.0), (20.0, 20.0), (-700.0, 300.0)]
            .into_iter()
            .flat_map(|(x, y)| triangle_at(x, y))
            .collect();
        let mut indices: Vec<u32> = (0..corners.len() as u32).collect();
        let cells = group(&mut indices, 6, [Vec3::X, Vec3::Y], |index| {
            corners[index as usize]
        });
        assert_eq!(cells.len(), 3);
        assert_eq!(cells[0].first, 6);
        assert_eq!(cells.iter().map(|cell| cell.count).sum::<u32>(), 12);
        for cell in &cells {
            let start = (cell.first - 6) as usize;
            for index in &indices[start..start + cell.count as usize] {
                let point = corners[*index as usize];
                assert!(point.cmpge(cell.low).all() && point.cmple(cell.high).all());
            }
        }
        let mut sorted = indices.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..12).collect::<Vec<_>>());
    }

    #[test]
    fn neighbouring_cells_are_drawn_in_one_call() {
        let cell = |first, count| Cell {
            first,
            count,
            low: Vec3::ZERO,
            high: Vec3::ZERO,
        };
        let cells = [cell(0, 30), cell(30, 30), cell(60, 90_000), cell(90_060, 3)];
        assert_eq!(
            runs(&cells, |cell| cell.count),
            [Range {
                start: 0,
                end: 90_063
            }]
        );
        let kept = runs(
            &cells,
            |cell| if cell.count == 90_000 { 0 } else { cell.count },
        );
        assert_eq!(kept, [0..60, 90_060..90_063]);
        assert!(runs(&cells, |_| 0).is_empty());
    }
}
