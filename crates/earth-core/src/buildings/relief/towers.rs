use super::super::FacadeKind;
use super::ground::{ground_floor, warehouse};
use super::plan::{
    ALUMINIUM, BARS, CONCRETE, DARK, GLASS, METAL, Opening, PORCH, Paint, Plan, RAIL_GLASS, STONE,
    Solid, TIMBER, WHITE, WOOD, bays,
};
use super::walls::{ReliefWall, chance, hashed};

pub(super) struct Building<'a> {
    pub wall: &'a ReliefWall,
    pub length: f32,
    pub height: f32,
    pub floor: f32,
    pub seed: u32,
}

impl Building<'_> {
    fn levels(&self) -> impl Iterator<Item = (u32, f32)> {
        let floor = self.floor;
        let most = ((self.height - 0.15) / floor).ceil().max(0.0) as u32;
        (1..most).map(move |level| (level, level as f32 * floor))
    }

    pub(super) fn cells(&self, target: f32) -> (u32, f32) {
        let cell = bays(self.length, target);
        ((self.length / cell).round() as u32, cell)
    }

    fn key(&self, column: u32, level: u32) -> u32 {
        hashed(self.wall.id ^ hashed(column * 977 + level + 17))
    }
}

pub(super) fn lay_out(plan: &mut Plan, wall: &ReliefWall) {
    let kind = wall.kind();
    let data = wall.data();
    let height = wall.height_m();
    let building = Building {
        wall,
        length: wall.length_m(),
        height,
        floor: height / ((data >> 3) & 127).max(1) as f32,
        seed: hashed((data >> 10) + kind * 128),
    };
    if kind == FacadeKind::Shed as u32 {
        warehouse(plan, &building);
        parapet(plan, &building);
        return;
    }
    if kind == FacadeKind::BalconyTower as u32 {
        balcony_tower(plan, &building);
    } else if kind == FacadeKind::GlassOffice as u32 {
        glass_office(plan, &building);
    } else if kind == FacadeKind::OldLowRise as u32 {
        old_low_rise(plan, &building);
    } else {
        ribbon_tower(plan, &building);
    }
    ground_floor(plan, &building, kind == FacadeKind::OldLowRise as u32);
    parapet(plan, &building);
}

fn parapet(plan: &mut Plan, building: &Building) {
    let top = building.height;
    plan.band([top - 0.16, top - 0.02], 0.09, STONE, Paint::Wall(0.95));
    plan.band(
        [top - 0.02, top + 0.03],
        0.1,
        METAL,
        Paint::Linear([0.2, 0.2, 0.21]),
    );
}

fn balcony_tower(plan: &mut Plan, building: &Building) {
    let (count, cell) = building.cells(3.4);
    let seed = building.seed;
    let pattern = (chance(seed, 20) * 2.99) as u32;
    let trim = if chance(seed, 22) >= 0.6 {
        Paint::Wall(0.55)
    } else {
        WHITE
    };
    let frame = if chance(seed, 23) >= 0.6 {
        DARK
    } else {
        Paint::Linear([0.75, 0.75, 0.75])
    };
    let has_glass_rail = chance(seed, 24) > 0.45;
    let has_louvres = chance(seed, 25) > 0.55;
    for (level, base) in building.levels() {
        for column in 0..count {
            let placed = column + 64;
            let is_balcony = match pattern {
                1 => placed % 3 != 1,
                2 => true,
                _ => placed % 2 == 0,
            };
            let left = column as f32 * cell;
            let key = building.key(column, level);
            if is_balcony {
                balcony(
                    plan,
                    building,
                    [left, left + cell],
                    base,
                    [trim, frame],
                    has_glass_rail,
                );
                continue;
            }
            let mut window = Opening::new(
                [left + cell * 0.2, left + cell * 0.8],
                [base + 0.95, base + building.floor - 0.45],
                0.2,
            );
            window.reveal = trim;
            if !plan.open(window) {
                continue;
            }
            plan.frame(&window, 0.06, frame);
            plan.mullion(&window, left + cell * 0.5, 0.045, frame);
            plan.ledge(
                [window.u[0] - 0.08, window.u[1] + 0.08],
                [window.v[0] - 0.08, window.v[0]],
                0.08,
                trim,
            );
            if has_louvres && chance(key, 204) > 0.45 {
                let width = (window.u[1] - window.u[0]) * 0.3;
                let side = if chance(key, 205) > 0.5 {
                    window.u[0]
                } else {
                    window.u[1] - width
                };
                plan.louvre(&window, side, width, TIMBER);
            } else {
                plan.dress(&window, key, frame);
            }
        }
    }
}

fn balcony(
    plan: &mut Plan,
    building: &Building,
    [left, right]: [f32; 2],
    base: f32,
    [trim, frame]: [Paint; 2],
    has_glass_rail: bool,
) {
    let floor = building.floor;
    let mut porch = Opening::new(
        [left + 0.18, right - 0.18],
        [base + 0.14, base + floor - 0.22],
        0.95,
    );
    porch.back = PORCH;
    porch.paint = Paint::Wall(0.7);
    porch.reveal = Paint::Wall(0.6);
    if !plan.open(porch) {
        return;
    }
    let door = Opening {
        u: [left + 0.55, right - 0.55],
        v: [base + 0.14, base + floor - 0.6],
        ..porch
    };
    if door.u[1] - door.u[0] > 0.5 {
        plan.solid(Solid {
            u: door.u,
            v: door.v,
            out: [-porch.depth, -porch.depth + 0.012],
            element: GLASS,
            paint: frame,
            casts: false,
            hole: Some([porch.u[0], porch.u[1], porch.v[0], porch.v[1]]),
        });
        plan.frame(&door, 0.07, frame);
        plan.mullion(&door, (door.u[0] + door.u[1]) / 2.0, 0.06, frame);
    }
    plan.ledge(
        [left + 0.03, right - 0.03],
        [base - 0.06, base + 0.14],
        0.6,
        trim,
    );
    let rail = [base + 0.14, base + 1.06];
    let panel = |u: [f32; 2], out: [f32; 2], element: u8, paint: Paint| Solid {
        u,
        v: rail,
        out,
        element,
        paint,
        casts: false,
        hole: None,
    };
    let (element, paint) = if has_glass_rail {
        (RAIL_GLASS, Paint::Linear([0.16, 0.30, 0.32]))
    } else {
        (BARS, frame)
    };
    plan.solid(panel(
        [left + 0.09, right - 0.09],
        [0.55, 0.565],
        element,
        paint,
    ));
    for side in [left + 0.07, right - 0.085] {
        plan.solid(panel([side, side + 0.015], [0.0, 0.55], element, paint));
    }
    for (u, out) in [
        ([left + 0.06, right - 0.06], [0.53, 0.59]),
        ([left + 0.06, left + 0.1], [0.0, 0.59]),
        ([right - 0.1, right - 0.06], [0.0, 0.59]),
    ] {
        plan.solid(Solid {
            u,
            v: [rail[1], rail[1] + 0.05],
            out,
            element: METAL,
            paint: frame,
            casts: true,
            hole: None,
        });
    }
    for side in [left, right - 0.07] {
        plan.solid(Solid {
            u: [side, side + 0.07],
            v: [base + 0.14, base + floor - 0.06],
            out: [0.0, 0.45],
            element: STONE,
            paint: trim,
            casts: true,
            hole: None,
        });
    }
}

fn glass_office(plan: &mut Plan, building: &Building) {
    let (count, cell) = building.cells(1.5);
    let frame = if chance(building.seed, 31) >= 0.5 {
        Paint::Linear([0.05, 0.06, 0.07])
    } else {
        ALUMINIUM
    };
    for (_, base) in building.levels() {
        for column in 0..count {
            let left = column as f32 * cell;
            let mut pane = Opening::new(
                [left + 0.045, left + cell - 0.045],
                [base + 0.8, base + building.floor - 0.05],
                0.08,
            );
            pane.reveal = frame;
            if plan.open(pane) {
                plan.frame(&pane, 0.035, frame);
            }
        }
        plan.band([base - 0.03, base + 0.03], 0.06, METAL, frame);
        plan.band([base + 0.74, base + 0.8], 0.045, METAL, frame);
    }
    if building.height > building.floor + 1.0 {
        for column in 0..=count {
            let at = column as f32 * cell;
            plan.solid(Solid {
                u: [at - 0.028, at + 0.028],
                v: [building.floor, building.height - 0.15],
                out: [0.0, 0.11],
                element: METAL,
                paint: frame,
                casts: true,
                hole: None,
            });
        }
    }
}

fn old_low_rise(plan: &mut Plan, building: &Building) {
    let (count, cell) = building.cells(2.3);
    let trim = if chance(building.seed, 41) >= 0.7 {
        Paint::Linear([0.28, 0.14, 0.07])
    } else {
        Paint::Linear([0.78, 0.76, 0.70])
    };
    let width = (cell * 0.6).min(1.15);
    let has_shutters = chance(building.seed, 42) > 0.65;
    for (level, base) in building.levels() {
        for column in 0..count {
            let left = column as f32 * cell + (cell - width) * 0.5;
            let mut window = Opening::new(
                [left, left + width],
                [base + 0.75, base + building.floor - 0.45],
                0.2,
            );
            window.reveal = trim;
            if !plan.open(window) {
                continue;
            }
            plan.frame(&window, 0.09, trim);
            plan.mullion(&window, left + width / 2.0, 0.05, trim);
            plan.ledge(
                [left - 0.1, left + width + 0.1],
                [base + 0.66, base + 0.75],
                0.11,
                trim,
            );
            plan.ledge(
                [left - 0.08, left + width + 0.08],
                [window.v[1], window.v[1] + 0.1],
                0.06,
                trim,
            );
            let key = building.key(column, level);
            if has_shutters && chance(key, 206) > 0.5 {
                for side in [left - 0.34, left + width + 0.03] {
                    plan.solid(Solid {
                        u: [side, side + 0.31],
                        v: window.v,
                        out: [0.0, 0.045],
                        element: WOOD,
                        paint: TIMBER,
                        casts: true,
                        hole: None,
                    });
                }
            } else {
                plan.dress(&window, key, trim);
            }
        }
        plan.band([base - 0.08, base + 0.08], 0.07, STONE, trim);
    }
}

fn ribbon_tower(plan: &mut Plan, building: &Building) {
    let (count, cell) = building.cells(2.6);
    let margin = (building.length * 0.12).min(0.9);
    let frame = Paint::Linear([0.62, 0.63, 0.64]);
    let span = [margin, building.length - margin];
    for (level, base) in building.levels() {
        let mut ribbon = Opening::new(span, [base + 0.98, base + building.floor - 0.35], 0.16);
        ribbon.u = [
            ribbon.u[0].max(building.wall.span[0] + 0.03),
            ribbon.u[1].min(building.wall.span[1] - 0.03),
        ];
        ribbon.reveal = frame;
        if plan.open(ribbon) {
            plan.frame(&ribbon, 0.05, frame);
            for column in 1..count {
                plan.mullion(&ribbon, column as f32 * cell, 0.06, frame);
            }
            plan.ledge(
                [ribbon.u[0] - 0.05, ribbon.u[1] + 0.05],
                [base + 0.9, base + 0.98],
                0.08,
                CONCRETE,
            );
        }
        for column in 0..count {
            let left = column as f32 * cell + cell * 0.62;
            let placed = chance(building.wall.id, (column + 64) * 131 + level + 64) > 0.6;
            if placed && left > span[0] && left + 0.75 < span[1] {
                plan.solid(Solid {
                    u: [left, left + 0.75],
                    v: [base + 0.38, base + 0.86],
                    out: [0.0, 0.3],
                    element: METAL,
                    paint: Paint::Linear([0.55, 0.56, 0.55]),
                    casts: true,
                    hole: None,
                });
            }
        }
    }
}
