use glam::DVec2;

use super::builder::{Builder, CONCRETE, Color, PLAIN, Point, SLABS, rectangle};
use super::mesh::Site;
use super::{Bridge, BridgeStyle};

const ASPHALT: Color = [0.055, 0.057, 0.062];
const SIDEWALK: Color = [0.40, 0.37, 0.32];
const CENTRE_LINE: Color = [0.62, 0.42, 0.03];
const CONCRETE_SIDE: Color = [0.36, 0.34, 0.29];
const CREAM: Color = [0.55, 0.50, 0.34];
const NASSAU_RED: Color = [0.33, 0.055, 0.045];
const NASSAU_YELLOW: Color = [0.66, 0.40, 0.055];
const IRON: Color = [0.055, 0.085, 0.075];
const DECK_DEPTH_M: f64 = 1.1;
const ARCH_CROWN_DEPTH_M: f64 = 0.9;
const LOWEST_CROWN_M: f64 = 3.3;
const LOWEST_END_M: f64 = 1.5;
const END_STEP_M: f64 = 0.55;
const RAMP_SHARE: f64 = 0.22;
const SIDEWALK_WIDTH_M: f64 = 2.0;
const PIER_LENGTH_M: f64 = 2.6;
const BED_M: f64 = -3.5;
const SPRING_M: f64 = 0.3;
const PIECE_M: f64 = 2.0;
const PARALLEL: f64 = 0.82;

pub struct Deck {
    pub ring: Vec<DVec2>,
    start: DVec2,
    along: DVec2,
    length_m: f64,
    ends: [f64; 2],
    rise_m: f64,
}

impl Deck {
    pub fn new(site: &Site, bridge: &Bridge) -> Option<Self> {
        let ring = site.flatten(bridge.rings.first()?);
        let axis = site.flatten(&bridge.axis);
        let length_m = axis[0].distance(axis[1]);
        if ring.len() < 3 || length_m < 1.0 {
            return None;
        }
        let ends =
            [axis[0], axis[1]].map(|end| (site.ground(end) + END_STEP_M).clamp(LOWEST_END_M, 9.0));
        let middle = (ends[0] + ends[1]) / 2.0;
        let rise_m = (LOWEST_CROWN_M - middle).max((length_m / 150.0).min(1.0));
        Some(Self {
            ring,
            start: axis[0],
            along: (axis[1] - axis[0]) / length_m,
            length_m,
            ends,
            rise_m,
        })
    }

    pub fn height(&self, at: DVec2) -> f64 {
        let t = ((at - self.start).dot(self.along) / self.length_m).clamp(0.0, 1.0);
        let ramp = |value: f64| {
            let share = (value / RAMP_SHARE).clamp(0.0, 1.0);
            share * share * (3.0 - 2.0 * share)
        };
        let straight = self.ends[0] + (self.ends[1] - self.ends[0]) * t;
        straight + self.rise_m * ramp(t) * ramp(1.0 - t)
    }

    pub fn contains(&self, at: DVec2) -> bool {
        let mut inside = false;
        for (index, a) in self.ring.iter().enumerate() {
            let b = self.ring[(index + 1) % self.ring.len()];
            if (a.y > at.y) != (b.y > at.y) && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x)
            {
                inside = !inside;
            }
        }
        inside
    }

    fn point(&self, at: DVec2, above: f64) -> Point {
        Point::new(at, self.height(at), above)
    }

    fn sides(&self) -> impl Iterator<Item = [DVec2; 2]> {
        let turns_left: f64 = (0..self.ring.len())
            .map(|i| self.ring[i].perp_dot(self.ring[(i + 1) % self.ring.len()]))
            .sum();
        (0..self.ring.len()).filter_map(move |index| {
            let a = self.ring[index];
            let b = self.ring[(index + 1) % self.ring.len()];
            let is_side = (b - a).normalize_or_zero().dot(self.along).abs() > PARALLEL;
            is_side.then_some(if turns_left > 0.0 { [a, b] } else { [b, a] })
        })
    }
}

pub fn build(builder: &mut Builder, site: &Site, bridge: &Bridge, deck: &Deck) {
    let rings: Vec<Vec<DVec2>> = bridge.rings.iter().map(|ring| site.flatten(ring)).collect();
    builder.flat(&rings, 5.0, &|at| deck.point(at, 0.0), ASPHALT, PLAIN);
    builder.flat(
        &rings,
        8.0,
        &|at| deck.point(at, -DECK_DEPTH_M),
        CONCRETE_SIDE,
        CONCRETE,
    );
    let piers: Vec<(f64, DVec2, f64)> = bridge
        .piers
        .iter()
        .map(|pier| (pier.along_m, site.flatten(&[pier.point])[0], pier.width_m))
        .collect();
    let spans: Vec<f64> = std::iter::once(0.0)
        .chain(piers.iter().map(|pier| pier.0))
        .chain(std::iter::once(deck.length_m))
        .collect();
    let pier_color = if bridge.style == BridgeStyle::Nassau {
        NASSAU_RED
    } else {
        CONCRETE_SIDE
    };
    for (_, centre, width) in &piers {
        let base = rectangle(*centre, deck.along.perp(), PIER_LENGTH_M, *width);
        let top = deck.height(*centre) - ARCH_CROWN_DEPTH_M;
        builder.prism(
            &base,
            Point::new(*centre, 0.0, 0.0),
            [BED_M, top],
            pier_color,
            CONCRETE,
        );
    }
    for [start, end] in deck.sides() {
        let length = start.distance(end);
        let count = (length / PIECE_M).ceil().max(1.0) as usize;
        let inward = (end - start).normalize_or_zero().perp();
        for index in 0..count {
            let a = start.lerp(end, index as f64 / count as f64);
            let b = start.lerp(end, (index + 1) as f64 / count as f64);
            fascia(builder, bridge.style, deck, &spans, [a, b]);
            let walk = [
                a,
                b,
                b + inward * SIDEWALK_WIDTH_M,
                a + inward * SIDEWALK_WIDTH_M,
            ];
            builder.quad(walk.map(|at| deck.point(at, 0.14)), SIDEWALK, SLABS);
            builder.quad(
                [
                    deck.point(walk[3], 0.0),
                    deck.point(walk[2], 0.0),
                    deck.point(walk[2], 0.14),
                    deck.point(walk[3], 0.14),
                ],
                SIDEWALK,
                PLAIN,
            );
            let inset = inward * 0.2;
            rail(builder, bridge.style, deck, [a + inset, b + inset], index);
        }
    }
    let steps = (deck.length_m / 4.0) as usize;
    for index in 1..steps.saturating_sub(1) {
        let at = |step: usize| deck.start + deck.along * (step as f64 * 4.0);
        builder.beam(
            [deck.point(at(index), 0.0), deck.point(at(index + 1), 0.0)],
            0.18,
            0.012,
            CENTRE_LINE,
            PLAIN,
        );
    }
}

fn fascia(
    builder: &mut Builder,
    style: BridgeStyle,
    deck: &Deck,
    spans: &[f64],
    [a, b]: [DVec2; 2],
) {
    let color = if style == BridgeStyle::Nassau {
        CREAM
    } else {
        CONCRETE_SIDE
    };
    let soffit = |at: DVec2| {
        let top = deck.height(at);
        if style != BridgeStyle::Nassau {
            return top - DECK_DEPTH_M;
        }
        let along = (at - deck.start).dot(deck.along).clamp(0.0, deck.length_m);
        let next = spans
            .iter()
            .position(|end| *end >= along)
            .unwrap_or(1)
            .max(1);
        let (from, to) = (spans[next - 1], spans[next.min(spans.len() - 1)]);
        let u = 2.0 * (along - from) / (to - from).max(1.0) - 1.0;
        let arch = (1.0 - u * u).max(0.0).sqrt();
        SPRING_M + (top - ARCH_CROWN_DEPTH_M - SPRING_M) * arch
    };
    let low = |at: DVec2| Point::new(at, soffit(at), 0.0);
    builder.quad(
        [low(a), low(b), deck.point(b, 0.14), deck.point(a, 0.14)],
        color,
        CONCRETE,
    );
}

fn rail(builder: &mut Builder, style: BridgeStyle, deck: &Deck, [a, b]: [DVec2; 2], index: usize) {
    let ends = |above: f64| [deck.point(a, above), deck.point(b, above)];
    let post = |builder: &mut Builder, at: DVec2, height: f64, width: f64, color: Color| {
        let base = rectangle(at, deck.along, width, width);
        builder.prism(&base, deck.point(at, 0.0), [0.0, height], color, PLAIN);
    };
    match style {
        BridgeStyle::Nassau => {
            builder.beam(ends(0.14), 0.3, 0.95, NASSAU_RED, PLAIN);
            let panel = [a.lerp(b, 0.2), a.lerp(b, 0.8)];
            builder.beam(
                panel.map(|at| deck.point(at, 0.34)),
                0.36,
                0.55,
                NASSAU_YELLOW,
                PLAIN,
            );
            if index.is_multiple_of(8) {
                post(builder, a, 1.5, 0.55, NASSAU_RED);
            }
        }
        BridgeStyle::Lattice => {
            builder.beam(ends(0.14), 0.22, 0.2, IRON, PLAIN);
            builder.beam(ends(1.75), 0.22, 0.2, IRON, PLAIN);
            for half in 0..2 {
                let from = a.lerp(b, f64::from(half) / 2.0);
                let to = a.lerp(b, f64::from(half + 1) / 2.0);
                for [low, high] in [[from, to], [to, from]] {
                    builder.beam(
                        [deck.point(low, 0.25), deck.point(high, 1.7)],
                        0.07,
                        0.09,
                        IRON,
                        PLAIN,
                    );
                }
            }
            post(builder, a, 1.9, 0.16, IRON);
        }
        BridgeStyle::Plain => {
            builder.beam(ends(1.1), 0.16, 0.12, CONCRETE_SIDE, PLAIN);
            builder.beam(ends(0.62), 0.08, 0.08, CONCRETE_SIDE, PLAIN);
            post(builder, a, 1.15, 0.2, CONCRETE_SIDE);
        }
    }
}
