use super::super::FacadeKind;
use super::balcony::{self, Balcony};
use super::ground::{ground_floor, warehouse};
use super::plan::{
    ALUMINIUM, CONCRETE, DARK, METAL, Opening, Paint, Plan, STONE, Solid, TIMBER, WHITE, WOOD, bays,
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
                let placed = Balcony {
                    span: [left, left + cell],
                    base,
                    key,
                    trim,
                    frame,
                    has_glass_rail,
                };
                balcony::lay_out(plan, building, placed);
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
            if plan.is_close && window.u[1] - window.u[0] > 1.2 && chance(key, 243) < 0.2 {
                balcony::air_unit(plan, window.u[0] + 0.1, base + 0.2, 0.0);
            }
        }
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
            if plan.is_close && chance(key, 246) < 0.12 {
                balcony::air_unit(plan, left + 0.1, base + 0.1, 0.0);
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
                balcony::air_unit(plan, left, base + 0.32, 0.0);
            }
        }
    }
}
