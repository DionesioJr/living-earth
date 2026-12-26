use glam::{DVec2, DVec3};

const FLAT_AREA_M2: f64 = 1.0e-4;

pub fn closest_on_triangle(point: DVec3, [a, b, c]: [DVec3; 3]) -> DVec3 {
    let (ab, ac, ap) = (b - a, c - a, point - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = point - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = point - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let total = va + vb + vc;
    if total.abs() < 1.0e-12 {
        return a;
    }
    a + ab * (vb / total) + ac * (vc / total)
}

fn closest_on_segment(point: DVec2, start: DVec2, end: DVec2) -> DVec2 {
    let along = end - start;
    let share = (point - start).dot(along) / along.length_squared().max(1.0e-12);
    start + along * share.clamp(0.0, 1.0)
}

pub fn closest_on_polygon(point: DVec2, polygon: &[DVec2]) -> DVec2 {
    let mut nearest = polygon[0];
    let (mut left, mut right) = (false, false);
    for (index, start) in polygon.iter().enumerate() {
        let end = polygon[(index + 1) % polygon.len()];
        let side = (end - *start).perp_dot(point - *start);
        left |= side > 1.0e-9;
        right |= side < -1.0e-9;
        let candidate = closest_on_segment(point, *start, end);
        if candidate.distance_squared(point) < nearest.distance_squared(point) {
            nearest = candidate;
        }
    }
    if left != right { point } else { nearest }
}

pub struct Slice {
    corners: [DVec2; 7],
    count: usize,
}

impl Slice {
    pub fn of(triangle: [DVec3; 3], low: f64, high: f64) -> Option<Self> {
        let mut kept = [DVec3::ZERO; 7];
        let mut count = 3;
        kept[..3].copy_from_slice(&triangle);
        for (side, limit) in [(1.0, low), (-1.0, high)] {
            let source = kept;
            let size = count;
            count = 0;
            for index in 0..size {
                let (from, to) = (source[index], source[(index + 1) % size]);
                let (a, b) = (side * (from.z - limit), side * (to.z - limit));
                if a >= 0.0 {
                    kept[count] = from;
                    count += 1;
                }
                if a * b < 0.0 {
                    kept[count] = from.lerp(to, a / (a - b));
                    count += 1;
                }
            }
            if count == 0 {
                return None;
            }
        }
        let mut corners = [DVec2::ZERO; 7];
        for (flat, corner) in corners.iter_mut().zip(&kept[..count]) {
            *flat = corner.truncate();
        }
        Some(Self { corners, count })
    }

    pub fn closest(&self, point: DVec2) -> DVec2 {
        closest_on_polygon(point, &self.corners[..self.count])
    }
}

pub fn is_cap([a, b, c]: [DVec3; 3]) -> bool {
    (b - a).truncate().perp_dot((c - a).truncate()).abs() > FLAT_AREA_M2
}

pub fn height_on(triangle: [DVec3; 3], at: DVec2) -> f64 {
    let [a, b, c] = triangle;
    let (ab, ac) = ((b - a).truncate(), (c - a).truncate());
    let area = ab.perp_dot(ac);
    let offset = at - a.truncate();
    let second = offset.perp_dot(ac) / area;
    let third = ab.perp_dot(offset) / area;
    let lowest = a.z.min(b.z).min(c.z);
    let highest = a.z.max(b.z).max(c.z);
    (a.z + (b.z - a.z) * second + (c.z - a.z) * third).clamp(lowest, highest)
}
