use glam::DVec2;

use super::code::{Role, STONE_FINISH, house_code};
use super::measure::percentile;
use super::{Corner, Look, MeshBuilder, SHORTEST_WALL_M, decimetres};
use crate::buildings::{FOUNDATION_M, SurfaceColor};
use crate::vector_tiles::LongitudeLatitude;

const METRES_PER_DEGREE: f64 = 111_195.0;
const EDGE_STEP_M: f64 = 2.0;
const INSIDE_STEP_M: f64 = 8.0;
const HIGH_SHARE: f64 = 0.9;
const LOW_SHARE: f64 = 0.05;
const TALLEST_PLINTH_M: f64 = 4.0;
const SMALLEST_PLINTH_M: f64 = 0.2;
const PLINTH_SHADE: f64 = 0.62;
const BARE_PLINTH: [u8; 3] = [170, 160, 146];

#[derive(Clone, Copy, Debug)]
pub struct Stance {
    pub floor_m: f64,
    pub lowest_m: f64,
}

impl Stance {
    pub fn of(ring: &[LongitudeLatitude], ground_m: impl Fn(f64, f64) -> f64) -> Self {
        let Some(&[longitude, latitude]) = ring.first() else {
            return Self {
                floor_m: 0.0,
                lowest_m: 0.0,
            };
        };
        let scale = DVec2::new(latitude.to_radians().cos(), 1.0) * METRES_PER_DEGREE;
        let origin = DVec2::new(longitude, latitude);
        let points: Vec<DVec2> = ring
            .iter()
            .map(|&point| (DVec2::from_array(point) - origin) * scale)
            .collect();
        let height = |point: DVec2| {
            let at = origin + point / scale;
            ground_m(at.y, at.x)
        };
        let mut around = along_the_edges(&points).map(&height).collect::<Vec<f64>>();
        let mut inside = within(&points).map(&height).collect::<Vec<f64>>();
        let lowest_m = around.iter().copied().fold(f64::INFINITY, f64::min);
        let mut high = percentile(&mut around, HIGH_SHARE);
        if !inside.is_empty() {
            high = high.max(percentile(&mut inside, HIGH_SHARE));
        }
        let low = percentile(&mut around, LOW_SHARE);
        Self {
            floor_m: high.min(low + TALLEST_PLINTH_M),
            lowest_m,
        }
    }

    pub(super) fn needs_plinth(self) -> bool {
        self.floor_m - self.lowest_m > SMALLEST_PLINTH_M
    }
}

fn along_the_edges(points: &[DVec2]) -> impl Iterator<Item = DVec2> {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .flat_map(|(&start, &end)| {
            let steps = (start.distance(end) / EDGE_STEP_M).ceil().max(1.0) as u32;
            (0..steps).map(move |step| start.lerp(end, f64::from(step) / f64::from(steps)))
        })
}

fn within(points: &[DVec2]) -> impl Iterator<Item = DVec2> {
    let (low, high) = points.iter().fold(
        (DVec2::INFINITY, DVec2::NEG_INFINITY),
        |(low, high), point| (low.min(*point), high.max(*point)),
    );
    let [columns, rows] = ((high - low) / INSIDE_STEP_M)
        .to_array()
        .map(|cells| cells.max(0.0) as u32);
    (0..rows)
        .flat_map(move |row| {
            (0..columns).map(move |column| {
                low + DVec2::new(f64::from(column) + 0.5, f64::from(row) + 0.5) * INSIDE_STEP_M
            })
        })
        .filter(|&point| surrounds(points, point))
}

fn surrounds(points: &[DVec2], at: DVec2) -> bool {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .filter(|(a, b)| {
            (a.y > at.y) != (b.y > at.y) && at.x < (b.x - a.x) * (at.y - a.y) / (b.y - a.y) + a.x
        })
        .count()
        % 2
        == 1
}

impl MeshBuilder {
    pub(super) fn add_plinth(&mut self, shape: &[Vec<DVec2>], [foot, floor]: [f64; 2], look: Look) {
        let SurfaceColor(wall) = look.color.unwrap_or(SurfaceColor(BARE_PLINTH));
        let stone = SurfaceColor(wall.map(|part| (f64::from(part) * PLINTH_SHADE) as u8));
        let code = house_code(Role::Gate, STONE_FINISH, 0, look.facade.seed);
        let lowest = foot + FOUNDATION_M;
        for ring in shape {
            for (index, start) in ring.iter().enumerate() {
                let end = ring[(index + 1) % ring.len()];
                let along = end - *start;
                if along.length() < SHORTEST_WALL_M {
                    continue;
                }
                let normal = DVec2::new(along.y, -along.x).normalize().extend(0.0);
                let first = self.corners.len() as u32;
                let length = decimetres(along.length());
                let tall = decimetres(floor - lowest);
                for (point, along_dm, level) in [
                    (*start, 0, foot),
                    (end, length, foot),
                    (end, length, floor),
                    (*start, 0, floor),
                ] {
                    self.corners.push(Corner {
                        position: point.extend(level),
                        above_ground: level - lowest,
                        normal,
                        has_known_height: look.has_known_height,
                        color: Some(stone),
                        facade: [along_dm, length, tall, code],
                    });
                }
                self.indices
                    .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
            }
        }
    }
}

#[cfg(test)]
mod tests;
