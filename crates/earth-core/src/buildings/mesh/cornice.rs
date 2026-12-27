use glam::{DVec2, DVec3};

use super::{Look, MeshBuilder};

const WIDEST_MITRE: f64 = 2.0;
const LONGEST_PIECE_M: f64 = 1.5;
const BESIDE_THE_WALL_M: f64 = 0.3;

struct Span {
    start: DVec2,
    end: DVec2,
    starts_at_corner: bool,
    ends_at_corner: bool,
}

fn outward(from: DVec2, to: DVec2) -> DVec2 {
    -(to - from).normalize_or_zero().perp()
}

fn free_spans(start: DVec2, end: DVec2, is_free: impl Fn(DVec2) -> bool) -> Vec<Span> {
    let count = (start.distance(end) / LONGEST_PIECE_M).ceil().max(1.0) as usize;
    let at = |piece: usize| start.lerp(end, piece as f64 / count as f64);
    let beside = outward(start, end) * BESIDE_THE_WALL_M;
    let mut spans: Vec<Span> = Vec::new();
    let mut was_free = false;
    for piece in 0..count {
        let free = is_free((at(piece) + at(piece + 1)) / 2.0 + beside);
        if free && was_free {
            if let Some(last) = spans.last_mut() {
                last.end = at(piece + 1);
                last.ends_at_corner = piece + 1 == count;
            }
        } else if free {
            spans.push(Span {
                start: at(piece),
                end: at(piece + 1),
                starts_at_corner: piece == 0,
                ends_at_corner: piece + 1 == count,
            });
        }
        was_free = free;
    }
    spans
}

impl MeshBuilder {
    pub(super) fn is_open(&self, at: DVec2, level: f64) -> bool {
        !self.neighbours.covers(at, level, self.current)
    }

    pub(super) fn add_cornice(
        &mut self,
        ring: &[DVec2],
        level: f64,
        depth: f64,
        thickness: f64,
        look: Look,
    ) {
        let count = ring.len();
        let walls: Vec<Vec<Span>> = (0..count)
            .map(|index| {
                let (start, end) = (ring[index], ring[(index + 1) % count]);
                free_spans(start, end, |at| self.is_open(at, level))
            })
            .collect();
        let mitre = |index: usize| {
            let point = ring[index];
            let before = outward(ring[(index + count - 1) % count], point);
            let after = outward(point, ring[(index + 1) % count]);
            let spread = (1.0 + before.dot(after)).max(2.0 / (WIDEST_MITRE * WIDEST_MITRE));
            point + (before + after) * (depth / spread)
        };
        let low = level - thickness;
        for index in 0..count {
            let out = outward(ring[index], ring[(index + 1) % count]);
            let before = walls[(index + count - 1) % count].last();
            let after = walls[(index + 1) % count].first();
            for span in &walls[index] {
                let turns_in = span.starts_at_corner && before.is_some_and(|s| s.ends_at_corner);
                let turns_out = span.ends_at_corner && after.is_some_and(|s| s.starts_at_corner);
                let near = if turns_in {
                    mitre(index)
                } else {
                    span.start + out * depth
                };
                let far = if turns_out {
                    mitre((index + 1) % count)
                } else {
                    span.end + out * depth
                };
                let [a, b, c, d] = [span.start, span.end, far, near];
                let along = (b - a).normalize_or_zero().extend(0.0);
                let faces = [
                    (d, c, out.extend(0.0), true),
                    (a, d, -along, !turns_in),
                    (c, b, along, !turns_out),
                ];
                for (from, to, facing, is_seen) in faces {
                    if is_seen {
                        self.add_quad(
                            [
                                from.extend(low),
                                to.extend(low),
                                to.extend(level),
                                from.extend(level),
                            ],
                            facing,
                            look,
                        );
                    }
                }
                for (height, facing) in [(level, DVec3::Z), (low, -DVec3::Z)] {
                    self.add_quad([a, b, c, d].map(|at| at.extend(height)), facing, look);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cornice_stops_where_the_next_building_begins() {
        let (start, end) = (DVec2::new(12.0, 0.0), DVec2::ZERO);
        let whole = free_spans(start, end, |_| true);
        assert_eq!(whole.len(), 1);
        assert!(whole[0].starts_at_corner && whole[0].ends_at_corner);
        let cut = free_spans(start, end, |at| at.x < 6.0);
        assert_eq!(cut.len(), 1);
        assert!(!cut[0].starts_at_corner && cut[0].ends_at_corner);
        assert!((cut[0].start.x - 6.0).abs() < 1e-9);
        assert!(free_spans(start, end, |_| false).is_empty());
    }
}
