use super::plan::{
    AIR_UNIT, ALUMINIUM, BARS, CLOTH, DARK, FOLIAGE, GLASS, METAL, Opening, PORCH, Paint, Plan,
    RAIL_GLASS, SMOOTH, STONE, Solid, TIMBER, WHITE,
};
use super::towers::Building;
use super::walls::chance;

const PLASTIC: Paint = Paint::Linear([0.66, 0.67, 0.66]);
const CLAY_POT: Paint = Paint::Linear([0.30, 0.10, 0.04]);
const LEAVES: [[f32; 3]; 3] = [[0.05, 0.14, 0.03], [0.09, 0.19, 0.04], [0.03, 0.10, 0.05]];
const FABRICS: [[f32; 3]; 5] = [
    [0.70, 0.69, 0.66],
    [0.05, 0.12, 0.35],
    [0.45, 0.04, 0.04],
    [0.65, 0.45, 0.06],
    [0.05, 0.25, 0.2],
];

fn loose(u: [f32; 2], v: [f32; 2], out: [f32; 2], element: u8, paint: Paint) -> Solid {
    Solid {
        u,
        v,
        out,
        element,
        paint,
        casts: false,
        hole: None,
    }
}

pub(super) fn air_unit(plan: &mut Plan, left: f32, bottom: f32, out: f32) {
    let u = [left, left + 0.82];
    let v = [bottom, bottom + 0.56];
    plan.solid(Solid {
        casts: true,
        hole: Some([u[0], u[1], v[0], v[1]]),
        ..loose(u, v, [out + 0.04, out + 0.34], AIR_UNIT, PLASTIC)
    });
    for side in [u[0] + 0.12, u[1] - 0.16] {
        plan.solid(loose(
            [side, side + 0.04],
            [bottom - 0.04, bottom],
            [out, out + 0.3],
            METAL,
            DARK,
        ));
    }
}

fn plant(plan: &mut Plan, at: f32, floor: f32, key: u32) {
    let size = 0.3 + chance(key, 211) * 0.4;
    let leaves = LEAVES[(chance(key, 212) * 2.99) as usize];
    plan.solid(loose(
        [at + 0.08, at + 0.36],
        [floor, floor + 0.3],
        [0.12, 0.4],
        SMOOTH,
        CLAY_POT,
    ));
    let u = [at, at + 0.22 + size * 0.6];
    let v = [floor + 0.26, floor + 0.3 + size * 1.5];
    for out in [[0.08, 0.3], [0.3, 0.46]] {
        plan.solid(Solid {
            hole: Some([u[0], u[1], v[0], v[1]]),
            casts: true,
            ..loose(u, v, out, FOLIAGE, Paint::Linear(leaves))
        });
    }
}

fn chair(plan: &mut Plan, at: f32, floor: f32, paint: Paint) {
    plan.solid(Solid {
        casts: true,
        ..loose(
            [at, at + 0.48],
            [floor + 0.42, floor + 0.48],
            [-0.1, 0.38],
            SMOOTH,
            paint,
        )
    });
    plan.solid(loose(
        [at, at + 0.48],
        [floor + 0.48, floor + 0.95],
        [-0.1, -0.04],
        SMOOTH,
        paint,
    ));
    for side in [at, at + 0.43] {
        plan.solid(loose(
            [side, side + 0.05],
            [floor, floor + 0.42],
            [-0.08, 0.36],
            SMOOTH,
            paint,
        ));
    }
}

fn washing(plan: &mut Plan, [left, right]: [f32; 2], floor: f32, key: u32) {
    let line = floor + 1.75;
    plan.solid(loose(
        [left, right],
        [line, line + 0.015],
        [0.18, 0.195],
        METAL,
        DARK,
    ));
    let mut at = left + 0.1;
    for piece in 0..4 {
        let width = 0.3 + chance(key, 220 + piece) * 0.35;
        if at + width > right - 0.05 {
            break;
        }
        let fabric = FABRICS[(chance(key, 230 + piece) * 4.99) as usize];
        let drop = 0.35 + chance(key, 240 + piece) * 0.5;
        plan.solid(Solid {
            hole: Some([at, at + width, line - drop, line]),
            casts: true,
            ..loose(
                [at, at + width],
                [line - drop, line],
                [0.18, 0.195],
                CLOTH,
                Paint::Linear(fabric),
            )
        });
        at += width + 0.08;
    }
}

fn contents(plan: &mut Plan, [left, right]: [f32; 2], floor: f32, key: u32) {
    let width = right - left;
    if width < 1.8 {
        return;
    }
    let flipped = chance(key, 213) > 0.5;
    let from_side = |offset: f32, size: f32| {
        if flipped {
            right - offset - size
        } else {
            left + offset
        }
    };
    if chance(key, 214) < 0.5 {
        plant(plan, from_side(0.12, 0.6), floor, key);
    }
    if chance(key, 215) < 0.18 {
        plant(
            plan,
            from_side(width - 0.7, 0.6),
            floor,
            key.wrapping_add(7),
        );
    } else if chance(key, 216) < 0.4 {
        let paint = if chance(key, 217) > 0.5 {
            WHITE
        } else {
            TIMBER
        };
        chair(plan, from_side(width - 0.75, 0.48), floor, paint);
        if width > 2.6 && chance(key, 218) > 0.5 {
            chair(plan, from_side(width - 1.45, 0.48), floor, paint);
        }
    }
    if chance(key, 219) < 0.14 {
        washing(plan, [left + 0.15, right - 0.15], floor, key);
    }
}

pub(super) struct Balcony {
    pub span: [f32; 2],
    pub base: f32,
    pub key: u32,
    pub trim: Paint,
    pub frame: Paint,
    pub has_glass_rail: bool,
}

pub(super) fn lay_out(plan: &mut Plan, building: &Building, balcony: Balcony) {
    let Balcony {
        span: [left, right],
        base,
        key,
        trim,
        frame,
        has_glass_rail,
    } = balcony;
    let floor = building.floor;
    let mut porch = Opening::new(
        [left + 0.18, right - 0.18],
        [base + 0.14, base + floor - 0.22],
        0.95,
    );
    porch.back = PORCH;
    porch.paint = Paint::Wall(0.85);
    porch.reveal = Paint::Wall(0.75);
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
            hole: Some([porch.u[0], porch.u[1], porch.v[0], porch.v[1]]),
            ..loose(
                door.u,
                door.v,
                [-porch.depth, -porch.depth + 0.012],
                GLASS,
                frame,
            )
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
    rail(plan, [left, right], base, frame, has_glass_rail);
    for side in [left, right - 0.07] {
        plan.solid(Solid {
            casts: true,
            ..loose(
                [side, side + 0.07],
                [base + 0.14, base + floor - 0.06],
                [0.0, 0.45],
                STONE,
                trim,
            )
        });
    }
    if !plan.is_close {
        return;
    }
    contents(plan, [left + 0.2, right - 0.2], base + 0.14, key);
    if chance(key, 241) < 0.3 {
        let at = if chance(key, 242) > 0.5 {
            left + 0.22
        } else {
            right - 1.04
        };
        air_unit(plan, at, base + floor - 0.9, -porch.depth);
    }
}

fn rail(plan: &mut Plan, [left, right]: [f32; 2], base: f32, frame: Paint, has_glass_rail: bool) {
    let rail = [base + 0.14, base + 1.06];
    let (element, paint) = if has_glass_rail {
        (RAIL_GLASS, Paint::Linear([0.30, 0.42, 0.44]))
    } else {
        (BARS, frame)
    };
    let panel = |u: [f32; 2], out: [f32; 2]| loose(u, rail, out, element, paint);
    plan.solid(panel([left + 0.09, right - 0.09], [0.55, 0.565]));
    for side in [left + 0.07, right - 0.085] {
        plan.solid(panel([side, side + 0.015], [0.0, 0.55]));
    }
    if has_glass_rail && plan.is_close {
        let span = right - left - 0.18;
        let posts = (span / 0.9).ceil().max(1.0);
        for post in 0..=posts as u32 {
            let at = left + 0.09 + span * post as f32 / posts;
            plan.solid(loose(
                [at - 0.015, at + 0.015],
                rail,
                [0.55, 0.585],
                METAL,
                ALUMINIUM,
            ));
        }
    }
    for (u, out) in [
        ([left + 0.06, right - 0.06], [0.53, 0.59]),
        ([left + 0.06, left + 0.1], [0.0, 0.59]),
        ([right - 0.1, right - 0.06], [0.0, 0.59]),
    ] {
        plan.solid(Solid {
            casts: true,
            ..loose(u, [rail[1], rail[1] + 0.05], out, METAL, frame)
        });
    }
}
