use super::Terrace;
use super::builder::{Builder, CONCRETE, Color, PAVERS, PLAIN};
use super::mesh::Site;

const FOOT_M: f64 = 0.45;
const TREAD: Color = [0.33, 0.10, 0.07];
const RISER: Color = [0.02, 0.10, 0.32];
const NOSING: Color = [0.78, 0.76, 0.70];
const NOSING_M: f64 = 0.12;

pub(super) fn build(builder: &mut Builder, site: &Site, terraces: &[Terrace]) {
    for terrace in terraces {
        let flat = site.flatten(&terrace.corners);
        let [left, right, far_right, far_left] = [flat[0], flat[1], flat[2], flat[3]];
        let ground = site.point(left.midpoint(far_right), 0.0);
        let steps = f64::from(terrace.steps.max(1));
        for step in 0..terrace.steps {
            let near = f64::from(step) / steps;
            let base = [
                left.lerp(far_left, near),
                right.lerp(far_right, near),
                far_right,
                far_left,
            ];
            let low = FOOT_M + terrace.rise_m * f64::from(step);
            let high = low + terrace.rise_m;
            builder.prism(&base, ground, [low, high], RISER, PLAIN);
            let into = (far_left - left).normalize_or_zero() * NOSING_M;
            let edge = [base[0], base[1], base[1] + into, base[0] + into];
            builder.prism(&edge, ground, [high, high + 0.015], NOSING, CONCRETE);
            let landing = 1.0 / steps * left.distance(far_left) - NOSING_M;
            if landing > NOSING_M {
                let depth = (far_left - left).normalize_or_zero() * landing;
                let tread = [edge[3], edge[2], edge[2] + depth, edge[3] + depth];
                builder.prism(&tread, ground, [high, high + 0.01], TREAD, PAVERS);
            }
        }
    }
}
