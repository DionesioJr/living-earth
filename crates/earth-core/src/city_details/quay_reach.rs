use std::collections::HashMap;

use glam::DVec2;

const CELL_M: f64 = 30.0;

#[derive(Default)]
pub struct QuayReach {
    cells: HashMap<(i32, i32), Vec<[DVec2; 2]>>,
}

fn cell_of(at: DVec2) -> (i32, i32) {
    (
        (at.x / CELL_M).floor() as i32,
        (at.y / CELL_M).floor() as i32,
    )
}

fn distance_to([start, end]: &[DVec2; 2], at: DVec2) -> f64 {
    let along = *end - *start;
    let share = (at - *start).dot(along) / along.length_squared().max(1.0e-9);
    at.distance(*start + along * share.clamp(0.0, 1.0))
}

impl QuayReach {
    pub fn new(quays: impl IntoIterator<Item = [DVec2; 2]>, reach_m: f64) -> Self {
        let mut cells: HashMap<(i32, i32), Vec<[DVec2; 2]>> = HashMap::new();
        let within = reach_m + CELL_M;
        for quay in quays {
            let low = cell_of(quay[0].min(quay[1]) - reach_m);
            let high = cell_of(quay[0].max(quay[1]) + reach_m);
            for x in low.0..=high.0 {
                for y in low.1..=high.1 {
                    let middle = (DVec2::new(f64::from(x), f64::from(y)) + 0.5) * CELL_M;
                    if distance_to(&quay, middle) <= within {
                        cells.entry((x, y)).or_default().push(quay);
                    }
                }
            }
        }
        Self { cells }
    }

    pub fn distance_m(&self, at: DVec2) -> f64 {
        self.cells
            .get(&cell_of(at))
            .into_iter()
            .flatten()
            .map(|quay| distance_to(quay, at))
            .fold(f64::INFINITY, f64::min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_quay_is_the_same_as_searching_all_of_them() {
        let point = |index: i32| {
            let index = f64::from(index);
            DVec2::new(
                (index * 37.7).rem_euclid(700.0),
                (index * 91.3).rem_euclid(500.0),
            ) - 250.0
        };
        let quays: Vec<[DVec2; 2]> = (0..12)
            .map(|index| [point(index), point(index + 40)])
            .collect();
        let reach = QuayReach::new(quays.iter().copied(), 60.0);
        for index in 0..2_000 {
            let at = point(index * 3 + 1);
            let all = quays
                .iter()
                .map(|quay| distance_to(quay, at))
                .fold(f64::INFINITY, f64::min);
            if all < 60.0 {
                assert_eq!(reach.distance_m(at), all);
            } else {
                assert!(reach.distance_m(at) >= 60.0);
            }
        }
    }
}
