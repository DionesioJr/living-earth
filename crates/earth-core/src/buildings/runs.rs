use glam::DVec2;

const SHARPEST_JOINED_TURN: f64 = 0.82;
const SHORTEST_EDGE_M: f64 = 0.01;

#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    pub start: DVec2,
    pub end: DVec2,
    pub along_m: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Run {
    pub edges: Vec<Edge>,
    pub length_m: f64,
}

impl Edge {
    pub fn length(&self) -> f64 {
        self.start.distance(self.end)
    }

    pub fn direction(&self) -> DVec2 {
        (self.end - self.start).normalize_or_zero()
    }

    pub fn outward(&self) -> DVec2 {
        -self.direction().perp()
    }
}

impl Run {
    pub fn bearing(&self) -> f64 {
        let sum: DVec2 = self
            .edges
            .iter()
            .map(|edge| edge.outward() * edge.length())
            .sum();
        sum.x.atan2(sum.y).to_degrees().rem_euclid(360.0)
    }

    pub fn at(&self, along_m: f64) -> Option<(&Edge, DVec2)> {
        let edge = self
            .edges
            .iter()
            .find(|edge| along_m <= edge.along_m + edge.length())?;
        let into = (along_m - edge.along_m).clamp(0.0, edge.length());
        Some((edge, edge.start + edge.direction() * into))
    }
}

pub(super) fn difference(a: f64, b: f64) -> f64 {
    ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs()
}

pub(super) fn runs(ring: &[DVec2]) -> Vec<Run> {
    let edges: Vec<(DVec2, DVec2)> = (0..ring.len())
        .map(|index| (ring[index], ring[(index + 1) % ring.len()]))
        .filter(|(start, end)| start.distance(*end) >= SHORTEST_EDGE_M)
        .collect();
    let joins = |index: usize| {
        let [(a, b), (c, d)] = [edges[(index + edges.len() - 1) % edges.len()], edges[index]];
        (b - a).normalize().dot((d - c).normalize()) >= SHARPEST_JOINED_TURN
    };
    let first = (0..edges.len()).find(|index| !joins(*index)).unwrap_or(0);
    let mut found: Vec<Run> = Vec::new();
    for step in 0..edges.len() {
        let index = (first + step) % edges.len();
        let (start, end) = edges[index];
        if step == 0 || !joins(index) {
            found.push(Run {
                edges: Vec::new(),
                length_m: 0.0,
            });
        }
        if let Some(run) = found.last_mut() {
            run.edges.push(Edge {
                start,
                end,
                along_m: run.length_m,
            });
            run.length_m += start.distance(end);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rounded_corner_joins_its_walls_and_a_square_one_does_not() {
        let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].map(DVec2::from);
        let found = runs(&square);
        assert_eq!(found.len(), 4);
        assert!((found[0].bearing() - 180.0).abs() < 1e-6);
        let round: Vec<DVec2> = (0..24)
            .map(|step| DVec2::from_angle(f64::from(step) * std::f64::consts::TAU / 24.0) * 5.0)
            .collect();
        let found = runs(&round);
        assert_eq!(found.len(), 1);
        assert!((found[0].length_m - 31.3).abs() < 0.1);
        assert!(difference(350.0, 10.0) - 20.0 < 1e-9);
    }
}
