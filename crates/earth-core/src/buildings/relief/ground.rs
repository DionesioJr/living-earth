use super::plan::{
    ALUMINIUM, CONCRETE, DARK, LAMP, METAL, Opening, PAINTED, Paint, Plan, STONE, Solid, TIMBER,
    TRIM, WHITE,
};
use super::towers::Building;
use super::walls::{chance, hashed};

pub(super) fn ground_floor(plan: &mut Plan, building: &Building, is_shop: bool) {
    let (count, cell) = building.cells(if is_shop { 3.4 } else { 4.2 });
    let floor = building.floor.min(building.height);
    let entrance = building.wall.id % count.max(1);
    for column in 0..count {
        let left = column as f32 * cell;
        let key = hashed(building.wall.id ^ (column + 640));
        let mut front = Opening::new(
            [left + 0.25, left + cell - 0.25],
            [0.03, floor - 0.6],
            if is_shop { 0.3 } else { 0.22 },
        );
        front.reveal = Paint::Wall(0.5);
        if !plan.open(front) {
            continue;
        }
        if is_shop {
            if chance(key, 80) > 0.6 {
                plan.solid(Solid {
                    u: front.u,
                    v: [front.v[1] - 0.2, front.v[1]],
                    out: [-front.depth, 0.02],
                    element: METAL,
                    paint: ALUMINIUM,
                    casts: true,
                    hole: None,
                });
            } else {
                plan.frame(&front, 0.06, DARK);
                plan.mullion(&front, left + cell * 0.5, 0.05, DARK);
            }
            plan.solid(Solid {
                u: [left + 0.2, left + cell - 0.2],
                v: [floor - 0.54, floor - 0.09],
                out: [0.0, 0.07],
                element: PAINTED,
                paint: WHITE,
                casts: true,
                hole: None,
            });
            continue;
        }
        plan.frame(&front, 0.07, DARK);
        let mut mullion = (front.u[0] / 1.4).floor() * 1.4 + 1.4;
        while mullion < front.u[1] - 0.1 {
            plan.mullion(&front, mullion, 0.07, DARK);
            mullion += 1.4;
        }
        if column == entrance {
            let middle = (front.u[0] + front.u[1]) / 2.0;
            let top = 2.4_f32.min(front.v[1] - 0.1);
            for at in [middle - 0.75, middle, middle + 0.75] {
                plan.inside(&front, [at - 0.04, at + 0.04], [0.03, top], TRIM, TIMBER);
            }
            plan.inside(
                &front,
                [middle - 0.75, middle + 0.75],
                [top, top + 0.09],
                TRIM,
                TIMBER,
            );
            plan.ledge(
                [middle - 1.3, middle + 1.3],
                [floor - 0.52, floor - 0.38],
                0.9,
                CONCRETE,
            );
            for side in [middle - 1.05, middle + 0.93] {
                plan.solid(Solid {
                    u: [side, side + 0.12],
                    v: [top - 0.35, top - 0.05],
                    out: [-front.depth, -front.depth + 0.12],
                    element: LAMP,
                    paint: WHITE,
                    casts: false,
                    hole: None,
                });
            }
        }
    }
    plan.band([floor - 0.08, floor + 0.05], 0.06, STONE, Paint::Wall(0.85));
}

pub(super) fn warehouse(plan: &mut Plan, building: &Building) {
    let height = building.height;
    let (count, cell) = building.cells(5.0);
    let top = height - 0.7;
    if height >= 3.5 {
        for column in 0..count {
            let left = column as f32 * cell;
            let strip = Opening::new([left + 0.6, left + cell - 0.6], [top - 0.7, top], 0.14);
            if plan.open(strip) {
                plan.frame(&strip, 0.04, ALUMINIUM);
                plan.mullion(&strip, left + cell * 0.5, 0.04, ALUMINIUM);
            }
        }
    }
    if building.length >= 6.0 {
        let (gates, gate_cell) = building.cells(11.0);
        let gate_top = (height * 0.75).min(4.2);
        for gate in 0..gates {
            let middle = gate as f32 * gate_cell + gate_cell * 0.5;
            let mut door = Opening::new([middle - 2.0, middle + 2.0], [0.32, gate_top], 0.35);
            door.reveal = Paint::Linear([0.2, 0.22, 0.24]);
            if !plan.open(door) {
                continue;
            }
            let [u0, u1] = door.u;
            for u in [[u0 - 0.12, u0], [u1, u1 + 0.12]] {
                plan.solid(Solid {
                    u,
                    v: [0.3, gate_top + 0.12],
                    out: [0.0, 0.08],
                    element: METAL,
                    paint: DARK,
                    casts: true,
                    hole: None,
                });
            }
            plan.ledge(
                [u0 - 0.3, u1 + 0.3],
                [gate_top + 0.14, gate_top + 0.26],
                0.7,
                ALUMINIUM,
            );
            plan.ledge([u0 - 0.35, u1 + 0.35], [-0.25, 0.32], 0.55, CONCRETE);
        }
    }
    for column in 0..=count {
        let at = column as f32 * cell;
        plan.solid(Solid {
            u: [at - 0.09, at + 0.09],
            v: [0.0, height - 0.16],
            out: [0.0, 0.07],
            element: STONE,
            paint: Paint::Wall(0.9),
            casts: true,
            hole: None,
        });
    }
}
