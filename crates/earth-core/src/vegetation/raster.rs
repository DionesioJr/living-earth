use crate::geodesy::SEMI_MAJOR_AXIS_M;
use crate::tile::{TileBounds, TileId};
use crate::vector_tiles::LongitudeLatitude;

pub const RASTER_CELLS: usize = 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Raster {
    bounds: TileBounds,
    cell_m: [f64; 2],
    pub(super) cells: Vec<u8>,
}

impl Raster {
    pub fn new(tile: TileId, value: u8) -> Self {
        let bounds = tile.bounds();
        let height = bounds.size.to_radians() * SEMI_MAJOR_AXIS_M / RASTER_CELLS as f64;
        let width = height * bounds.latitude(0.5).to_radians().cos().max(0.01);
        Self {
            bounds,
            cell_m: [width, height],
            cells: vec![value; RASTER_CELLS * RASTER_CELLS],
        }
    }

    pub fn at(&self, column_fraction: f64, row_fraction: f64) -> u8 {
        let index = |fraction: f64| {
            ((fraction * RASTER_CELLS as f64).max(0.0) as usize).min(RASTER_CELLS - 1)
        };
        self.cells[index(row_fraction) * RASTER_CELLS + index(column_fraction)]
    }

    fn place(&self, [longitude, latitude]: LongitudeLatitude) -> [f64; 2] {
        let (column, row) = self.bounds.fractions(latitude, longitude);
        [column, row].map(|fraction| fraction * RASTER_CELLS as f64)
    }

    pub fn fill(&mut self, rings: &[Vec<LongitudeLatitude>], value: u8) {
        let edges: Vec<[[f64; 2]; 2]> = rings
            .iter()
            .flat_map(|ring| {
                (0..ring.len()).map(|index| {
                    [
                        self.place(ring[index]),
                        self.place(ring[(index + 1) % ring.len()]),
                    ]
                })
            })
            .collect();
        let rows = edges.iter().flatten().map(|point| point[1]);
        let top = rows.clone().fold(f64::INFINITY, f64::min);
        let bottom = rows.fold(f64::NEG_INFINITY, f64::max);
        if top.is_nan() || top > RASTER_CELLS as f64 || bottom < 0.0 {
            return;
        }
        let mut crossings = Vec::new();
        for row in (top.max(0.0) as usize)..(bottom.ceil().max(0.0) as usize).min(RASTER_CELLS) {
            let level = row as f64 + 0.5;
            crossings.clear();
            let crossed = edges
                .iter()
                .filter(|[from, to]| (from[1] <= level) != (to[1] <= level));
            crossings.extend(crossed.map(|[from, to]| {
                from[0] + (level - from[1]) / (to[1] - from[1]) * (to[0] - from[0])
            }));
            crossings.sort_unstable_by(f64::total_cmp);
            for span in crossings.as_chunks::<2>().0 {
                self.span(row, span[0], span[1], value);
            }
        }
    }

    fn span(&mut self, row: usize, from: f64, to: f64, value: u8) {
        let first = (from - 0.5).ceil().clamp(0.0, RASTER_CELLS as f64) as usize;
        let last = (to - 0.5).ceil().clamp(0.0, RASTER_CELLS as f64) as usize;
        let start = row * RASTER_CELLS;
        if first < last {
            self.cells[start + first..start + last].fill(value);
        }
    }

    pub fn stroke(&mut self, points: &[LongitudeLatitude], half_width_m: f64, value: u8) {
        let [width, height] = self.cell_m;
        for pair in points.windows(2) {
            let [from, to] =
                [self.place(pair[0]), self.place(pair[1])].map(|[x, y]| [x * width, y * height]);
            let low = [from[0].min(to[0]), from[1].min(to[1])].map(|value| value - half_width_m);
            let high = [from[0].max(to[0]), from[1].max(to[1])].map(|value| value + half_width_m);
            let cell = |metres: f64, size: f64| {
                (metres / size).floor().clamp(0.0, RASTER_CELLS as f64) as usize
            };
            let along = [to[0] - from[0], to[1] - from[1]];
            let length_squared = (along[0] * along[0] + along[1] * along[1]).max(1e-9);
            for row in cell(low[1], height)..(cell(high[1], height) + 1).min(RASTER_CELLS) {
                for column in cell(low[0], width)..(cell(high[0], width) + 1).min(RASTER_CELLS) {
                    let point = [(column as f64 + 0.5) * width, (row as f64 + 0.5) * height];
                    let offset = [point[0] - from[0], point[1] - from[1]];
                    let t = ((offset[0] * along[0] + offset[1] * along[1]) / length_squared)
                        .clamp(0.0, 1.0);
                    let distance = (offset[0] - along[0] * t).hypot(offset[1] - along[1] * t);
                    if distance <= half_width_m {
                        self.cells[row * RASTER_CELLS + column] = value;
                    }
                }
            }
        }
    }

    pub fn disc(&mut self, center: LongitudeLatitude, radius_m: f64, value: u8) {
        self.stroke(&[center, center], radius_m, value);
    }

    pub(super) fn near(&self, reach_m: f64, is_source: impl Fn(u8) -> bool) -> Vec<bool> {
        let marked: Vec<bool> = self.cells.iter().map(|cell| is_source(*cell)).collect();
        let [across, down] = self.cell_m.map(|size| (reach_m / size).round() as usize);
        let spread = |source: &[bool], reach: usize, along_rows: bool| {
            let mut result = vec![false; source.len()];
            for line in 0..RASTER_CELLS {
                let index = |at: usize| {
                    if along_rows {
                        line * RASTER_CELLS + at
                    } else {
                        at * RASTER_CELLS + line
                    }
                };
                let mut left = 0_usize;
                for at in 0..RASTER_CELLS + reach {
                    if at < RASTER_CELLS && source[index(at)] {
                        left = 2 * reach + 1;
                    }
                    if at >= reach && left > 0 {
                        result[index(at - reach)] = true;
                    }
                    left = left.saturating_sub(1);
                }
            }
            result
        };
        spread(&spread(&marked, across, true), down, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile() -> TileId {
        TileId::containing(14, -8.05, -34.9)
    }

    fn corner(column: f64, row: f64) -> LongitudeLatitude {
        let bounds = tile().bounds();
        [
            bounds.longitude(column / RASTER_CELLS as f64),
            bounds.latitude(row / RASTER_CELLS as f64),
        ]
    }

    #[test]
    fn fills_the_inside_of_rings_and_keeps_holes() {
        let mut raster = Raster::new(tile(), 0);
        let square = |from: f64, to: f64| {
            vec![
                corner(from, from),
                corner(to, from),
                corner(to, to),
                corner(from, to),
            ]
        };
        raster.fill(&[square(100.0, 200.0), square(140.0, 160.0)], 1);
        let at = |cell: f64| raster.at(cell / RASTER_CELLS as f64, cell / RASTER_CELLS as f64);
        assert_eq!([at(120.5), at(150.5), at(250.5)], [1, 0, 0]);
    }

    #[test]
    fn strokes_reach_their_width_and_spread_their_neighbourhood() {
        let mut raster = Raster::new(tile(), 0);
        raster.stroke(&[corner(100.0, 500.0), corner(900.0, 500.0)], 5.0, 1);
        let at = |row: f64| raster.at(0.5, row / RASTER_CELLS as f64);
        assert_eq!([at(500.5), at(503.5), at(510.5)], [1, 1, 0]);
        let near = raster.near(10.0, |cell| cell == 1);
        assert!(near[508 * RASTER_CELLS + 512] && !near[540 * RASTER_CELLS + 512]);
    }
}
