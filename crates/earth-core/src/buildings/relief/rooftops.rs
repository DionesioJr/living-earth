use glam::{Vec2, Vec3};

use super::super::FacadeKind;
use super::emit::{Emitter, Look};
use super::plan::{
    AIR_UNIT, ALUMINIUM, CONCRETE, DARK, MEMBRANE, METAL, Paint, SMOOTH, SOLAR, STONE, linear,
};
use super::surfaces::{Covering, Roof};
use super::walls::{chance, hashed};

const TOWER_M: f32 = 19.0;
const WHITE_TANK: Paint = Paint::Linear([0.62, 0.62, 0.58]);
const BLUE_TANK: Paint = Paint::Linear([0.03, 0.16, 0.42]);
const RENDER: Paint = Paint::Linear([0.52, 0.50, 0.45]);
const GREYS: [[u8; 3]; 4] = [
    [128, 126, 120],
    [96, 98, 100],
    [150, 140, 124],
    [112, 108, 104],
];

struct Deck<'a> {
    roof: &'a Roof,
    origin: Vec3,
    along: Vec3,
    across: Vec3,
    outline: Vec<[Vec2; 2]>,
    low: Vec2,
    high: Vec2,
    taken: Vec<(Vec2, f32)>,
    seed: u32,
    draws: u32,
    area_m2: f32,
}

impl Deck<'_> {
    fn flat(&self, point: Vec3) -> Vec2 {
        let apart = point - self.origin;
        Vec2::new(apart.dot(self.along), apart.dot(self.across))
    }

    fn inside(&self, point: Vec2) -> bool {
        self.outline
            .iter()
            .filter(|[a, b]| {
                (a.y > point.y) != (b.y > point.y)
                    && point.x < a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x)
            })
            .count()
            % 2
            == 1
    }

    fn margin(&self, point: Vec2) -> f32 {
        self.outline
            .iter()
            .map(|[a, b]| {
                let span = *b - *a;
                let share = ((point - *a).dot(span) / span.length_squared()).clamp(0.0, 1.0);
                point.distance(*a + span * share)
            })
            .fold(f32::INFINITY, f32::min)
    }

    fn draw(&mut self) -> f32 {
        self.draws += 1;
        chance(self.seed, 400 + self.draws)
    }

    fn place(&mut self, radius: f32) -> Option<Vec3> {
        for _ in 0..14 {
            let spread = Vec2::new(self.draw(), self.draw());
            let point = self.low + (self.high - self.low) * spread;
            let is_free = self
                .taken
                .iter()
                .all(|(other, size)| other.distance(point) > size + radius);
            if is_free && self.inside(point) && self.margin(point) > radius + 0.25 {
                self.taken.push((point, radius));
                return Some(self.origin + self.along * point.x + self.across * point.y);
            }
        }
        None
    }

    fn block(&self, emitter: &mut Emitter, base: Vec3, size: [f32; 3], look: &Look) {
        let up = self.roof.up;
        emitter.block(
            base + up * (size[2] / 2.0),
            [
                self.along * (size[0] / 2.0),
                self.across * (size[1] / 2.0),
                up * (size[2] / 2.0),
            ],
            look,
        );
    }
}

fn deck<'a>(roof: &'a Roof, offset: Vec3, seed: u32) -> Option<Deck<'a>> {
    let points: Vec<Vec3> = roof
        .corners
        .iter()
        .map(|corner| corner.point + offset)
        .collect();
    let longest = roof.edges.iter().max_by(|a, b| {
        let length =
            |edge: &[u16; 2]| points[usize::from(edge[0])].distance(points[usize::from(edge[1])]);
        length(a).total_cmp(&length(b))
    })?;
    let origin = points[usize::from(longest[0])];
    let span = points[usize::from(longest[1])] - origin;
    let along = (span - roof.up * span.dot(roof.up)).try_normalize()?;
    let mut deck = Deck {
        roof,
        origin,
        along,
        across: roof.up.cross(along),
        outline: Vec::new(),
        low: Vec2::INFINITY,
        high: Vec2::NEG_INFINITY,
        taken: Vec::new(),
        seed,
        draws: 0,
        area_m2: 0.0,
    };
    deck.outline = roof
        .edges
        .iter()
        .map(|edge| edge.map(|end| deck.flat(points[usize::from(end)])))
        .collect();
    for [a, _] in &deck.outline {
        deck.low = deck.low.min(*a);
        deck.high = deck.high.max(*a);
    }
    deck.area_m2 = roof
        .triangles
        .iter()
        .map(|triangle| {
            let [a, b, c] = triangle.map(|index| points[usize::from(index)]);
            (b - a).cross(c - a).length() / 2.0
        })
        .sum();
    for point in points {
        let flat = deck.flat(point);
        deck.low = deck.low.min(flat);
        deck.high = deck.high.max(flat);
    }
    Some(deck)
}

fn membrane(emitter: &mut Emitter, deck: &Deck, offset: Vec3) {
    let roof = deck.roof;
    let [red, green, blue, alpha] = roof.color;
    let color = if alpha > 0 {
        [red, green, blue]
    } else {
        GREYS[(deck.seed % 4) as usize]
    };
    let look = Look::new(MEMBRANE, Paint::Linear(linear(color)));
    for triangle in &roof.triangles {
        let points =
            triangle.map(|index| roof.corners[usize::from(index)].point + offset + roof.up * 0.04);
        let at = points.map(|point| deck.flat(point));
        emitter.triangle(points, at, roof.up, &look);
    }
}

fn guard_rail(emitter: &mut Emitter, deck: &Deck, offset: Vec3) {
    let roof = deck.roof;
    let up = roof.up;
    let look = Look::new(METAL, ALUMINIUM).sized(0.05);
    for (pair, walled) in roof.edges.iter().zip(&roof.walled) {
        let [a, b] = pair.map(|end| roof.corners[usize::from(end)].point + offset);
        let length = a.distance(b);
        let Some(along) = (b - a).try_normalize() else {
            continue;
        };
        if *walled || length < 0.8 {
            continue;
        }
        let across = up.cross(along);
        emitter.block(
            (a + b) / 2.0 + up * 1.08,
            [along * (length / 2.0), across * 0.03, up * 0.03],
            &look,
        );
        let posts = (length / 1.6).ceil().max(1.0) as u32;
        for post in 0..=posts {
            let at = a + along * (length * post as f32 / posts as f32);
            emitter.block(
                at + up * 0.54,
                [along * 0.025, across * 0.025, up * 0.54],
                &look,
            );
        }
    }
}

fn machine_room(emitter: &mut Emitter, deck: &mut Deck) {
    let width = 2.6 + deck.draw() * 1.6;
    let Some(base) = deck.place(width * 0.75) else {
        return;
    };
    let room = Look::new(STONE, RENDER).casting();
    let up = deck.roof.up;
    deck.block(emitter, base, [width, width * 0.8, 2.7], &room);
    deck.block(
        emitter,
        base + up * 2.7,
        [width + 0.24, width * 0.8 + 0.24, 0.12],
        &Look::new(STONE, CONCRETE).casting().sized(0.12),
    );
    let face = base - deck.across * (width * 0.4 + 0.02);
    deck.block(
        emitter,
        face - deck.along * (width * 0.2),
        [0.85, 0.04, 2.05],
        &Look::new(SMOOTH, DARK).sized(0.3),
    );
    let tank = base + up * 2.82;
    let size = [width * 0.62, width * 0.55, 1.5 + deck.draw() * 0.8];
    deck.block(emitter, tank, size, &Look::new(STONE, WHITE_TANK).casting());
    deck.block(
        emitter,
        tank + up * size[2],
        [0.6, 0.6, 0.08],
        &Look::new(METAL, ALUMINIUM).sized(0.08),
    );
}

fn antennas(emitter: &mut Emitter, deck: &mut Deck) {
    let count = (deck.draw() * 3.4) as u32;
    let up = deck.roof.up;
    for _ in 0..count {
        let Some(base) = deck.place(0.5) else {
            return;
        };
        let height = 2.0 + deck.draw() * 4.0;
        let steel = Look::new(SMOOTH, Paint::Linear([0.2, 0.2, 0.21])).sized(0.06);
        deck.block(emitter, base, [0.07, 0.07, height], &steel);
        for (share, width) in [(0.98, 0.9), (0.86, 0.7), (0.74, 0.5)] {
            deck.block(
                emitter,
                base + up * (height * share),
                [width, 0.035, 0.035],
                &steel,
            );
        }
    }
}

fn condensers(emitter: &mut Emitter, deck: &mut Deck, most: u32) {
    let by_area = (deck.area_m2 / 90.0).min(3.0 * most as f32);
    let count = (deck.draw() * (most as f32 + 0.99) + by_area) as u32;
    for _ in 0..count {
        let Some(base) = deck.place(0.75) else {
            return;
        };
        let look = Look::new(AIR_UNIT, Paint::Linear([0.66, 0.67, 0.66]))
            .casting()
            .framed(0.9, 0.62);
        deck.block(emitter, base, [0.9, 0.36, 0.62], &look);
    }
}

fn round_tank(emitter: &mut Emitter, deck: &mut Deck) {
    let radius = 0.55 + deck.draw() * 0.25;
    let Some(base) = deck.place(radius + 0.2) else {
        return;
    };
    let up = deck.roof.up;
    let look = Look::new(SMOOTH, BLUE_TANK).casting();
    deck.block(
        emitter,
        base,
        [radius * 1.6, radius * 1.6, 0.2],
        &Look::new(STONE, CONCRETE),
    );
    let sides = 10;
    let rim = |step: u32| {
        let angle = step as f32 / sides as f32 * std::f32::consts::TAU;
        deck.along * angle.cos() + deck.across * angle.sin()
    };
    let [low, high] = [0.2, 0.2 + radius * 1.5].map(|height| base + up * height);
    for step in 0..sides {
        let [a, b] = [rim(step) * radius, rim(step + 1) * radius];
        let normal = (rim(step) + rim(step + 1)).normalize_or_zero();
        emitter.quad([low + a, low + b, high + b, high + a], normal, &look);
        let peak = high + up * (radius * 0.3);
        emitter.quad([high + a, high + b, peak, peak], up, &look);
    }
}

fn solar(emitter: &mut Emitter, deck: &mut Deck) {
    let columns = 2 + (deck.draw() * 3.0) as u32;
    let rows = 1 + (deck.draw() * 2.0) as u32;
    let size = [columns as f32 * 1.05, rows as f32 * 2.1];
    let Some(base) = deck.place(size[0].max(size[1]) * 0.55) else {
        return;
    };
    let up = deck.roof.up;
    let look = Look::new(SOLAR, Paint::Linear([0.012, 0.02, 0.06]))
        .casting()
        .framed(size[0], size[1]);
    for row in 0..rows {
        let near = base + deck.across * (row as f32 * 2.1 - size[1] / 2.0);
        let low = near - deck.along * (size[0] / 2.0) + up * 0.15;
        let wide = deck.along * size[0];
        let tilt = deck.across * 1.6 + up * 0.45;
        let normal = wide.cross(tilt).normalize_or_zero();
        let normal = if normal.dot(up) < 0.0 {
            -normal
        } else {
            normal
        };
        emitter.quad(
            [low, low + wide, low + wide + tilt, low + tilt],
            normal,
            &look,
        );
    }
}

pub(super) fn lay_out(emitter: &mut Emitter, roof: &Roof, offset: Vec3, is_close: bool) {
    if roof.covering != Covering::Flat {
        return;
    }
    let Some(owner) = roof.owner else {
        return;
    };
    let seed = hashed(owner.id ^ 0x5007);
    let Some(mut deck) = deck(roof, offset, seed) else {
        return;
    };
    membrane(emitter, &deck, offset);
    let is = |kind: FacadeKind| owner.kind == kind as u32;
    let is_house = is(FacadeKind::House);
    if is_house {
        if chance(seed, 401) < 0.08 {
            solar(emitter, &mut deck);
        }
        return;
    }
    if is(FacadeKind::Shed) {
        condensers(emitter, &mut deck, 2);
        if chance(seed, 402) < 0.3 {
            solar(emitter, &mut deck);
        }
        return;
    }
    let is_tower = owner.height_m >= TOWER_M;
    if is_tower {
        machine_room(emitter, &mut deck);
        condensers(
            emitter,
            &mut deck,
            if is(FacadeKind::GlassOffice) { 7 } else { 4 },
        );
        if chance(seed, 403) < 0.18 {
            solar(emitter, &mut deck);
        }
        if is_close {
            guard_rail(emitter, &deck, offset);
            antennas(emitter, &mut deck);
        }
        return;
    }
    if chance(seed, 404) < 0.7 {
        round_tank(emitter, &mut deck);
    }
    condensers(emitter, &mut deck, 3);
    if chance(seed, 405) < 0.15 {
        solar(emitter, &mut deck);
    }
}
