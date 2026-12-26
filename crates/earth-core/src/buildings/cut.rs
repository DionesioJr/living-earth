use glam::DVec2;

const SHORTEST_EDGE_M: f64 = 0.02;

pub(super) fn below(ring: &[DVec2], axis: DVec2, limit: f64) -> Vec<DVec2> {
    let mut kept: Vec<DVec2> = Vec::with_capacity(ring.len() + 2);
    for (index, from) in ring.iter().enumerate() {
        let to = ring[(index + 1) % ring.len()];
        let (a, b) = (from.dot(axis) - limit, to.dot(axis) - limit);
        if a <= 0.0 {
            kept.push(*from);
        }
        if a * b < 0.0 {
            kept.push(from.lerp(to, a / (a - b)));
        }
    }
    kept.dedup_by(|a, b| a.distance(*b) < SHORTEST_EDGE_M);
    if kept.len() > 1 && kept[0].distance(kept[kept.len() - 1]) < SHORTEST_EDGE_M {
        kept.pop();
    }
    if kept.len() < 3 { Vec::new() } else { kept }
}

pub(super) fn span(ring: &[DVec2], axis: DVec2) -> [f64; 2] {
    ring.iter()
        .map(|point| point.dot(axis))
        .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], value| {
            [low.min(value), high.max(value)]
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_keeps_only_the_part_below_the_line() {
        let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].map(DVec2::from);
        let lower = below(&square, DVec2::Y, 4.0);
        assert_eq!(span(&lower, DVec2::Y), [0.0, 4.0]);
        assert_eq!(span(&lower, DVec2::X), [0.0, 10.0]);
        assert!(below(&square, DVec2::Y, -1.0).is_empty());
        assert_eq!(below(&square, DVec2::Y, 20.0).len(), 4);
    }
}
