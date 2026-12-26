use glam::{DVec2, DVec3};

use super::super::super::SurfaceColor;
use super::super::super::cut::{below, span};
use super::super::super::houses::{Finish, draw, pick};
use super::super::lot::{Doorway, spans};
use super::super::{MeshBuilder, area};
use super::{House, ON_THE_CUT_M, Panel, Role};

const SHALLOWEST_HOUSE_M: f64 = 6.5;
const SMALLEST_BODY_M2: f64 = 24.0;
const YARD_SHARE: f64 = 0.24;
const YARD_DEPTH_M: [f64; 2] = [1.6, 3.2];
const WALL_HEIGHTS_M: [f64; 4] = [1.7, 1.9, 2.1, 2.4];
const WALL_THICKNESS_M: f64 = 0.15;
const NARROWEST_GATE_WALL_M: f64 = 2.4;
const GARAGE_GATE_M: f64 = 2.8;
const DOOR_GATE_M: f64 = 1.1;
const PORCH_HEIGHT_M: [f64; 2] = [2.75, 2.45];
const PORCH_SHARE: f64 = 0.65;
const STEPS: u32 = 9;
const STEP_RUN_M: f64 = 0.32;
const STAIR_WIDTH_M: f64 = 0.9;
const LANDING_M: f64 = 2.9;

pub(super) struct Yard {
    pub body: Vec<DVec2>,
    ring: Vec<DVec2>,
    line: f64,
    pub depth: f64,
}

pub(super) fn split(outline: &[DVec2], front: DVec2, is_front_joined: bool) -> Option<Yard> {
    let [back, ahead] = span(outline, front);
    if ahead - back < SHALLOWEST_HOUSE_M || is_front_joined {
        return None;
    }
    let depth = ((ahead - back) * YARD_SHARE).clamp(YARD_DEPTH_M[0], YARD_DEPTH_M[1]);
    let line = ahead - depth;
    let body = below(outline, front, line);
    let ring = below(outline, -front, -line);
    (!body.is_empty() && !ring.is_empty() && area(&body) >= SMALLEST_BODY_M2).then_some(Yard {
        body,
        ring,
        line,
        depth,
    })
}

fn gates(
    house: &House,
    [start, along]: [DVec2; 2],
    length: f64,
    doorway: Option<Doorway>,
) -> Vec<(f64, f64)> {
    let facing = |point: DVec2| {
        let at = (point - start).dot(along);
        (0.0..=length).contains(&at).then_some(at)
    };
    let mut wanted = Vec::new();
    if let Some(doorway) = doorway {
        wanted.extend(facing(doorway.door).map(|at| (at, DOOR_GATE_M)));
        wanted.extend(
            doorway
                .garage
                .and_then(facing)
                .map(|at| (at, GARAGE_GATE_M)),
        );
    }
    if wanted.is_empty() {
        let share = [0.2, 0.5, 0.8][draw(house.seed, 16) as usize % 3];
        let width = if length >= 5.5 && !draw(house.seed, 15).is_multiple_of(4) {
            GARAGE_GATE_M
        } else {
            DOOR_GATE_M
        };
        wanted.push((length * share, width));
    }
    wanted
}

impl Yard {
    fn front_of_body(&self, front: DVec2) -> [f64; 2] {
        let aside = front.perp();
        self.body
            .iter()
            .filter(|point| (point.dot(front) - self.line).abs() < 0.3)
            .map(|point| point.dot(aside))
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], value| {
                [low.min(value), high.max(value)]
            })
    }
}

impl MeshBuilder {
    pub(super) fn add_yard(
        &mut self,
        house: &House,
        yard: &Yard,
        [wall, gate]: [SurfaceColor; 2],
        doorway: Option<Doorway>,
    ) {
        let top = pick(&WALL_HEIGHTS_M, house.seed, 17);
        let plain = Panel {
            role: Role::Plain,
            finish: house.kind.front as u16,
            color: wall,
        };
        let metal = Panel {
            role: Role::Gate,
            finish: Finish::Paint as u16,
            color: gate,
        };
        for (index, start) in yard.ring.iter().enumerate() {
            let end = yard.ring[(index + 1) % yard.ring.len()];
            let length = start.distance(end);
            let is_cut = [*start, end]
                .iter()
                .all(|point| (point.dot(house.front) - yard.line).abs() < ON_THE_CUT_M);
            if is_cut || length < 0.3 {
                continue;
            }
            let along = (end - *start) / length;
            let outward = DVec2::new(along.y, -along.x);
            let faces_street = house.quadrant(outward) == 0;
            if !faces_street || length < NARROWEST_GATE_WALL_M {
                self.add_fence(house, [*start, end], top, outward, &plain);
                continue;
            }
            let wanted = gates(house, [*start, along], length, doorway);
            for span in spans(length, &wanted) {
                let edge = [*start + along * span.from, *start + along * span.to];
                let panel = if span.is_gate { &metal } else { &plain };
                self.add_fence(house, edge, top, outward, panel);
            }
        }
    }

    fn add_fence(
        &mut self,
        house: &House,
        [start, end]: [DVec2; 2],
        height: f64,
        outward: DVec2,
        panel: &Panel,
    ) {
        if start.distance(end) < 0.1 {
            return;
        }
        let inset = -outward * WALL_THICKNESS_M;
        let [first, last] = [start, end].map(|point| house.ground_at(point) + height);
        self.add_panel(
            house,
            [start, end],
            house.foot,
            [first, last],
            outward,
            panel,
        );
        let inner = [end + inset, start + inset];
        self.add_panel(house, inner, house.foot, [last, first], -outward, panel);
        let cap = [
            start.extend(first),
            end.extend(last),
            (end + inset).extend(last),
            (start + inset).extend(first),
        ];
        self.add_plate(house, &cap, DVec3::Z, panel.color);
    }

    pub(super) fn add_porch(
        &mut self,
        house: &House,
        yard: &Yard,
        ground: f64,
        color: SurfaceColor,
    ) {
        let [low, high] = yard.front_of_body(house.front);
        if high - low < 2.0 {
            return;
        }
        let aside = house.front.perp();
        let at = |u: f64, out: f64, height: f64| {
            (aside * u + house.front * (yard.line + out)).extend(ground + height)
        };
        let reach = yard.depth * PORCH_SHARE;
        let plate = [
            at(low, 0.0, PORCH_HEIGHT_M[0]),
            at(high, 0.0, PORCH_HEIGHT_M[0]),
            at(high, reach, PORCH_HEIGHT_M[1]),
            at(low, reach, PORCH_HEIGHT_M[1]),
        ];
        self.add_plate(house, &plate, DVec3::Z, color);
        self.add_plate(house, &plate, -DVec3::Z, color);
        for u in [low + 0.1, high - 0.1] {
            let post = [-0.06, 0.06].map(|side| {
                [
                    at(u + side, reach - 0.1, house.foot - ground),
                    at(u + side, reach - 0.1, PORCH_HEIGHT_M[1]),
                ]
            });
            let face = [post[0][0], post[1][0], post[1][1], post[0][1]];
            self.add_plate(house, &face, house.front.extend(0.0), color);
        }
    }

    pub(super) fn add_stairs(
        &mut self,
        house: &House,
        yard: &Yard,
        ground: f64,
        color: SurfaceColor,
    ) {
        let [low, high] = yard.front_of_body(house.front);
        let run = f64::from(STEPS) * STEP_RUN_M;
        if high - low < run + 1.0 || yard.depth < STAIR_WIDTH_M + 0.4 {
            return;
        }
        let aside = house.front.perp();
        let at = |u: f64, out: f64, z: f64| {
            (aside * (low + u) + house.front * (yard.line + out)).extend(z)
        };
        for step in 0..STEPS {
            let [near, far] = [step, step + 1].map(|index| 0.2 + f64::from(index) * STEP_RUN_M);
            let top = ground + LANDING_M * f64::from(step + 1) / f64::from(STEPS);
            let tread = [
                at(near, 0.0, top),
                at(far, 0.0, top),
                at(far, STAIR_WIDTH_M, top),
                at(near, STAIR_WIDTH_M, top),
            ];
            self.add_plate(house, &tread, DVec3::Z, color);
            let riser = [
                at(near, 0.0, house.foot),
                at(near, STAIR_WIDTH_M, house.foot),
                at(near, STAIR_WIDTH_M, top),
                at(near, 0.0, top),
            ];
            self.add_plate(house, &riser, (-aside).extend(0.0), color);
            let flank = [
                at(near, STAIR_WIDTH_M, house.foot),
                at(far, STAIR_WIDTH_M, house.foot),
                at(far, STAIR_WIDTH_M, top),
                at(near, STAIR_WIDTH_M, top),
            ];
            self.add_plate(house, &flank, house.front.extend(0.0), color);
        }
    }
}
