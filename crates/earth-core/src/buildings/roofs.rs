use glam::DVec2;

use super::outline::enclosing_rectangle;

const LARGEST_OVERHANG_M: f64 = 0.2;
const RECTANGULAR: f64 = 0.8;
const SMALLEST_M2: f64 = 25.0;
const LARGEST_M2: f64 = 3_000.0;
const TALLEST_M: f64 = 16.0;
const RISE_PER_WIDTH: f64 = 0.24;
const HIGHEST_RISE_M: f64 = 3.0;
const WIDEST_INSET_M: f64 = 1.8;
pub const CLAY: [[u8; 3]; 4] = [[150, 76, 50], [134, 66, 46], [164, 92, 62], [122, 70, 54]];

const SMALLEST_TURRET_M: f64 = 1.5;
const LARGEST_TURRET_M: f64 = 6.0;
const LOWEST_TURRET_M: f64 = 9.0;
const ROUNDNESS: f64 = 0.8;
const FEWEST_TURRET_SIDES: usize = 6;
pub const SLATE: [u8; 3] = [112, 118, 124];

pub fn turret(outline: &[DVec2], height_m: f64) -> Option<(DVec2, f64)> {
    if outline.len() < FEWEST_TURRET_SIDES || height_m < LOWEST_TURRET_M {
        return None;
    }
    let centre = outline.iter().sum::<DVec2>() / outline.len() as f64;
    let radius = outline
        .iter()
        .map(|point| point.distance(centre))
        .fold(0.0, f64::max);
    let is_round = signed_area(outline).abs() >= ROUNDNESS * std::f64::consts::PI * radius * radius;
    (is_round && (SMALLEST_TURRET_M..=LARGEST_TURRET_M).contains(&radius))
        .then_some((centre, radius))
}

pub enum RoofShape {
    Pitched {
        corners: [DVec2; 4],
        ridge: [DVec2; 2],
        rise_m: f64,
    },
    Inset {
        inner: Vec<DVec2>,
        rise_m: f64,
    },
}

impl RoofShape {
    pub fn stays_over(&self, outline: &[DVec2]) -> bool {
        match self {
            Self::Pitched { corners, .. } => corners.iter().all(|corner| {
                outline
                    .iter()
                    .any(|point| point.distance(*corner) < LARGEST_OVERHANG_M)
            }),
            Self::Inset { .. } => true,
        }
    }
}

pub fn suits(footprint_m2: f64, height_m: f64, rings: usize) -> bool {
    rings == 1 && height_m <= TALLEST_M && (SMALLEST_M2..=LARGEST_M2).contains(&footprint_m2)
}

fn signed_area(ring: &[DVec2]) -> f64 {
    (0..ring.len())
        .map(|index| ring[index].perp_dot(ring[(index + 1) % ring.len()]))
        .sum::<f64>()
        / 2.0
}

pub fn shape(outline: &[DVec2], is_hipped: bool) -> Option<RoofShape> {
    let rectangle = enclosing_rectangle(outline);
    let corners: [DVec2; 4] = rectangle.try_into().ok()?;
    let area = signed_area(outline).abs();
    let [first, second] = [
        corners[0].distance(corners[1]),
        corners[1].distance(corners[2]),
    ];
    let short = first.min(second);
    if area >= RECTANGULAR * first * second {
        let [a, b, c, d] = if first >= second {
            corners
        } else {
            [corners[1], corners[2], corners[3], corners[0]]
        };
        let along = (b - a).normalize_or_zero();
        let inset = if is_hipped {
            along * (short / 2.0)
        } else {
            DVec2::ZERO
        };
        return Some(RoofShape::Pitched {
            corners: [a, b, c, d],
            ridge: [(a + d) / 2.0 + inset, (b + c) / 2.0 - inset],
            rise_m: (short * RISE_PER_WIDTH).min(HIGHEST_RISE_M),
        });
    }
    let inset_m = (area.sqrt() * 0.18).min(WIDEST_INSET_M);
    let turn = signed_area(outline).signum();
    let inward = |from: DVec2, to: DVec2| (to - from).normalize_or_zero().perp() * turn;
    let count = outline.len();
    let inner: Vec<DVec2> = (0..count)
        .map(|index| {
            let point = outline[index];
            let before = inward(outline[(index + count - 1) % count], point);
            let after = inward(point, outline[(index + 1) % count]);
            let spread = (1.0 + before.dot(after)).max(0.5);
            point + (before + after) * (inset_m / spread)
        })
        .collect();
    let keeps_direction = (0..count).all(|index| {
        let next = (index + 1) % count;
        (inner[next] - inner[index]).dot(outline[next] - outline[index]) > 0.0
    });
    keeps_direction.then_some(RoofShape::Inset {
        inner,
        rise_m: inset_m * 0.55,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(points: &[(f64, f64)]) -> Vec<DVec2> {
        points.iter().map(|(x, y)| DVec2::new(*x, *y)).collect()
    }

    #[test]
    fn only_tall_round_towers_get_domes() {
        let round: Vec<DVec2> = (0..8)
            .map(|index| DVec2::from_angle(f64::from(index) * std::f64::consts::TAU / 8.0) * 3.0)
            .collect();
        assert!(turret(&round, 12.0).is_some());
        assert!(turret(&round, 5.0).is_none());
        assert!(
            turret(
                &ring(&[(0.0, 0.0), (6.0, 0.0), (6.0, 6.0), (0.0, 6.0)]),
                12.0
            )
            .is_none()
        );
    }

    #[test]
    fn a_rectangle_gets_a_ridge_along_its_long_side() {
        let outline = ring(&[(0.0, 0.0), (6.0, 0.0), (6.0, 20.0), (0.0, 20.0)]);
        let Some(RoofShape::Pitched { ridge, rise_m, .. }) = shape(&outline, false) else {
            panic!("expected a pitched roof");
        };
        assert!((ridge[0].distance(ridge[1]) - 20.0).abs() < 0.01);
        assert!((ridge[0].x - 3.0).abs() < 0.01 && rise_m > 1.0);
    }

    #[test]
    fn an_irregular_outline_gets_a_slope_inside_its_walls() {
        let outline = ring(&[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 8.0),
            (8.0, 8.0),
            (8.0, 20.0),
            (0.0, 20.0),
        ]);
        let Some(RoofShape::Inset { inner, .. }) = shape(&outline, false) else {
            panic!("expected an inset roof");
        };
        assert_eq!(inner.len(), outline.len());
        assert!(signed_area(&inner).abs() < signed_area(&outline).abs());
    }
}
