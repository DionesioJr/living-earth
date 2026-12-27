use std::collections::HashMap;

use glam::DVec2;

const CELL_M: f64 = 24.0;

struct Body {
    outline: Vec<DVec2>,
    top_m: f64,
}

#[derive(Default)]
pub(super) struct Neighbours {
    bodies: Vec<Body>,
    cells: HashMap<(i32, i32), Vec<u32>>,
}

fn cell_of(at: DVec2) -> (i32, i32) {
    (
        (at.x / CELL_M).floor() as i32,
        (at.y / CELL_M).floor() as i32,
    )
}

fn is_inside(at: DVec2, outline: &[DVec2]) -> bool {
    let mut inside = false;
    for (index, start) in outline.iter().enumerate() {
        let end = outline[(index + 1) % outline.len()];
        if (start.y > at.y) != (end.y > at.y)
            && at.x < (end.x - start.x) * (at.y - start.y) / (end.y - start.y) + start.x
        {
            inside = !inside;
        }
    }
    inside
}

impl Neighbours {
    pub fn add(&mut self, outline: Vec<DVec2>, top_m: f64) {
        let index = self.bodies.len() as u32;
        if outline.len() >= 3 {
            let low = outline.iter().copied().fold(DVec2::INFINITY, DVec2::min);
            let high = outline
                .iter()
                .copied()
                .fold(DVec2::NEG_INFINITY, DVec2::max);
            let (first, last) = (cell_of(low), cell_of(high));
            for x in first.0..=last.0 {
                for y in first.1..=last.1 {
                    self.cells.entry((x, y)).or_default().push(index);
                }
            }
        }
        self.bodies.push(Body { outline, top_m });
    }

    pub fn covers(&self, at: DVec2, level_m: f64, own: usize) -> bool {
        self.cells
            .get(&cell_of(at))
            .into_iter()
            .flatten()
            .map(|index| *index as usize)
            .filter(|index| *index != own)
            .map(|index| &self.bodies[index])
            .any(|body| body.top_m > level_m && is_inside(at, &body.outline))
    }
}
