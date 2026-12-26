use super::balcony::air_unit;
use super::plan::{
    ALUMINIUM, BARS, CONCRETE, DARK, JOINERY, LAMP, METAL, Opening, PAINTED, Paint, Plan, STONE,
    Solid, TIMBER, WHITE, WOOD,
};
use super::walls::{ReliefWall, chance, hashed};

const FRONT_ROLE: u32 = 0;
const SIDE_ROLE: u32 = 1;
const BACK_ROLE: u32 = 2;
const SHOP_ROLE: u32 = 4;
const GATE_ROLE: u32 = 6;
const ROOF_ROLE: u32 = 7;
const COLONIAL_FINISH: u32 = 3;

struct House<'a> {
    wall: &'a ReliefWall,
    length: f32,
    height: f32,
    floors: u32,
    seed: u32,
}

pub(super) fn lay_out(plan: &mut Plan, wall: &ReliefWall) {
    let data = wall.data();
    let role = (data >> 3) & 7;
    let finish = (data >> 6) & 3;
    let house = House {
        wall,
        length: wall.length_m(),
        height: wall.height_m(),
        floors: ((data >> 8) & 3) + 1,
        seed: hashed((data >> 10) + 4 * 128),
    };
    if role == ROOF_ROLE {
        return;
    }
    if role == GATE_ROLE {
        plan.band(
            [house.height - 0.08, house.height + 0.01],
            0.04,
            METAL,
            Paint::Wall(0.6),
        );
        return;
    }
    if role == FRONT_ROLE && finish == COLONIAL_FINISH {
        colonial(plan, &house);
        return;
    }
    if house.length >= 1.5 && house.height >= 2.0 {
        match role {
            FRONT_ROLE | SHOP_ROLE => front(plan, &house, role == SHOP_ROLE),
            SIDE_ROLE => openings(plan, &house, 0.35),
            BACK_ROLE => openings(plan, &house, 0.55),
            _ => {}
        }
    }
    if role == FRONT_ROLE || role == SHOP_ROLE {
        plan.band(
            [house.height - 0.12, house.height + 0.012],
            0.075,
            STONE,
            WHITE,
        );
    } else {
        plan.band(
            [house.height - 0.07, house.height + 0.01],
            0.05,
            STONE,
            Paint::Wall(0.8),
        );
    }
}

fn front(plan: &mut Plan, house: &House, is_shop: bool) {
    let floors = house.floors as f32;
    let storey = (house.height / floors).max(2.4);
    let count = (house.length / 2.2 + 0.5).floor().max(1.0);
    let cell = house.length / count;
    let id = house.wall.id;
    let seed = house.seed;
    let ceiling = (floors * storey).min(house.height) - 0.1;
    let trim = if chance(seed, 50) > 0.6 {
        TIMBER
    } else {
        WHITE
    };
    let door_column = (chance(id, 51) * count).floor() as u32;
    let columns = count as u32;
    let has_rails = house.floors > 1 && chance(seed, 58) > 0.6;
    for level in 0..house.floors {
        let base = level as f32 * storey;
        let is_ground = level == 0;
        for column in 0..columns {
            let left = column as f32 * cell;
            let middle = left + cell * 0.5;
            if is_shop && is_ground {
                shopfront(plan, house, [left, left + cell], storey, column);
                continue;
            }
            let is_door = is_ground && column == door_column;
            let is_garage = is_ground
                && !is_door
                && columns >= 3
                && column == (door_column + 1) % columns
                && chance(id, 52) > 0.45;
            if is_door {
                door(
                    plan,
                    [middle - 0.46, middle + 0.46],
                    2.15,
                    trim,
                    door_paint(id),
                );
            } else if is_garage {
                door(
                    plan,
                    [left + 0.1, left + cell - 0.1],
                    2.3,
                    trim,
                    door_paint(id),
                );
            } else if house.length > 1.9 {
                let half = (cell * 0.33).min(0.62);
                let top = base + 2.2_f32.min(storey - 0.35);
                let mut window =
                    Opening::new([middle - half, middle + half], [base + 1.0, top], 0.14);
                window.reveal = trim;
                if top > ceiling + 0.05 || !plan.open(window) {
                    continue;
                }
                plan.frame(&window, 0.06, trim);
                plan.mullion(&window, middle, 0.045, trim);
                plan.ledge(
                    [window.u[0] - 0.07, window.u[1] + 0.07],
                    [window.v[0] - 0.07, window.v[0]],
                    0.09,
                    CONCRETE,
                );
                if is_ground && chance(seed, 53) > 0.25 {
                    plan.solid(Solid {
                        u: window.u,
                        v: window.v,
                        out: [0.015, 0.03],
                        element: BARS,
                        paint: DARK,
                        casts: false,
                        hole: None,
                    });
                } else {
                    let key = hashed(id ^ hashed(column * 977 + level + 3));
                    plan.dress(&window, key, trim);
                    if plan.is_close && !is_ground && chance(key, 244) < 0.25 {
                        air_unit(plan, middle - 0.4, base + 0.3, 0.0);
                    }
                }
            }
        }
        if level > 0 {
            let depth = if has_rails { 0.3 } else { 0.08 };
            plan.band([base - 0.07, base + 0.1], depth, STONE, trim);
            if has_rails && base + 1.1 < house.height {
                let span = [house.wall.span[0] + 0.03, house.wall.span[1] - 0.03];
                plan.solid(Solid {
                    u: span,
                    v: [base + 0.1, base + 1.0],
                    out: [0.26, 0.28],
                    element: BARS,
                    paint: DARK,
                    casts: false,
                    hole: None,
                });
                plan.solid(Solid {
                    u: span,
                    v: [base + 1.0, base + 1.05],
                    out: [0.24, 0.3],
                    element: METAL,
                    paint: DARK,
                    casts: true,
                    hole: None,
                });
            }
        }
    }
}

fn door_paint(id: u32) -> Paint {
    const PAINTS: [[f32; 3]; 4] = [
        [0.05, 0.12, 0.2],
        [0.2, 0.06, 0.03],
        [0.06, 0.16, 0.09],
        [0.36, 0.35, 0.32],
    ];
    if chance(id, 55) > 0.5 {
        TIMBER
    } else {
        Paint::Linear(PAINTS[(chance(id, 54) * 3.99) as usize])
    }
}

fn door(plan: &mut Plan, u: [f32; 2], top: f32, trim: Paint, door_paint: Paint) {
    let mut leaf = Opening::new(u, [0.02, top], 0.14);
    leaf.reveal = trim;
    leaf.back = JOINERY;
    leaf.paint = door_paint;
    if !plan.open(leaf) {
        return;
    }
    plan.frame(&leaf, 0.05, trim);
    plan.leaves(&leaf, top - 0.08, false, door_paint);
    plan.solid(Solid {
        u: [u[1] + 0.16, u[1] + 0.28],
        v: [top - 0.2, top + 0.02],
        out: [0.0, 0.1],
        element: LAMP,
        paint: WHITE,
        casts: false,
        hole: None,
    });
    plan.ledge([u[0] - 0.1, u[1] + 0.1], [-0.2, 0.02], 0.3, CONCRETE);
    plan.ledge(
        [u[0] - 0.2, u[1] + 0.2],
        [top + 0.12, top + 0.2],
        0.35,
        Paint::Wall(0.8),
    );
}

fn shopfront(plan: &mut Plan, house: &House, [left, right]: [f32; 2], storey: f32, column: u32) {
    let mut front = Opening::new([left + 0.18, right - 0.18], [0.02, storey - 0.65], 0.26);
    front.reveal = DARK;
    if !plan.open(front) {
        return;
    }
    if chance(house.wall.id, column + 64) <= 0.55 {
        plan.frame(&front, 0.05, ALUMINIUM);
        plan.mullion(&front, (left + right) / 2.0, 0.05, ALUMINIUM);
    }
    plan.solid(Solid {
        u: [left + 0.12, right - 0.12],
        v: [storey - 0.6, storey - 0.06],
        out: [0.0, 0.08],
        element: PAINTED,
        paint: WHITE,
        casts: true,
        hole: None,
    });
    plan.ledge(
        [left + 0.05, right - 0.05],
        [storey - 0.68, storey - 0.62],
        0.55,
        Paint::Linear([0.2, 0.2, 0.22]),
    );
}

fn colonial(plan: &mut Plan, house: &House) {
    let floors = house.floors as f32;
    let storey = ((house.height - 0.6) / floors).max(2.4);
    let count = (house.length / 1.7 + 0.5).floor().max(1.0);
    let cell = house.length / count;
    let id = house.wall.id;
    let door_column = (chance(id, 51) * count).floor() as u32;
    let white = Paint::Linear([0.80, 0.79, 0.75]);
    let leaves = [
        white,
        Paint::Linear([0.05, 0.16, 0.1]),
        Paint::Linear([0.04, 0.1, 0.24]),
        Paint::Linear([0.2, 0.07, 0.03]),
    ];
    let leaf = leaves[(chance(id, 52) * 3.99) as usize];
    if house.length > 1.8 {
        for level in 0..house.floors {
            let base = level as f32 * storey;
            for column in 0..count as u32 {
                let middle = column as f32 * cell + cell * 0.5;
                let is_door = column == door_column && level == 0;
                let half = (cell * 0.3).min(0.46);
                let sill = if is_door { 0.05 } else { 0.75 };
                let top = 2.55_f32.min(storey - 0.3);
                let mut opening = Opening::new(
                    [middle - half, middle + half],
                    [base + sill, base + top],
                    0.18,
                );
                opening.reveal = white;
                opening.back = JOINERY;
                if !plan.open(opening) {
                    continue;
                }
                let [u0, u1] = opening.u;
                let [v0, v1] = opening.v;
                for u in [[u0 - 0.12, u0], [u1, u1 + 0.12]] {
                    plan.ledge(u, [v0, v1], 0.055, white);
                }
                plan.ledge([u0 - 0.14, u1 + 0.14], [v1, v1 + 0.15], 0.08, white);
                if !is_door {
                    plan.ledge([u0 - 0.15, u1 + 0.15], [v0 - 0.12, v0], 0.11, white);
                }
                plan.leaves(&opening, v1 - 0.49, !is_door, leaf);
                plan.inside(&opening, [u0, u1], [v1 - 0.49, v1 - 0.43], WOOD, leaf);
            }
        }
    }
    let cornice = floors * storey;
    plan.band([cornice, cornice + 0.09], 0.11, STONE, white);
    plan.band([cornice + 0.09, cornice + 0.2], 0.17, STONE, white);
    plan.band(
        [house.height - 0.12, house.height + 0.012],
        0.09,
        STONE,
        white,
    );
    plan.band([-0.1, 0.4], 0.035, STONE, Paint::Linear([0.56, 0.55, 0.52]));
}

fn openings(plan: &mut Plan, house: &House, share: f32) {
    let floors = house.floors as f32;
    let storey = (house.height / floors).max(2.4);
    let count = (house.length / 3.0 + 0.5).floor().max(1.0);
    let cell = house.length / count;
    let ceiling = (floors * storey).min(house.height) - 0.1;
    let frame = Paint::Linear([0.45, 0.45, 0.44]);
    for level in 0..house.floors {
        for column in 0..count as u32 {
            if chance(house.wall.id, (column + 64) * 31 + level + 64) >= share {
                continue;
            }
            let base = level as f32 * storey;
            let middle = column as f32 * cell + cell * 0.5;
            let half = (cell * 0.3).min(0.45);
            let top = base + 2.1_f32.min(storey - 0.4);
            let mut window = Opening::new([middle - half, middle + half], [base + 1.25, top], 0.12);
            window.reveal = Paint::Wall(0.85);
            if top > ceiling + 0.05 || !plan.open(window) {
                continue;
            }
            plan.frame(&window, 0.05, frame);
            plan.mullion(&window, middle, 0.035, frame);
            plan.ledge(
                [window.u[0] - 0.05, window.u[1] + 0.05],
                [window.v[0] - 0.06, window.v[0]],
                0.07,
                CONCRETE,
            );
            if plan.is_close && chance(house.wall.id, (column + 64) * 37 + level + 245) < 0.18 {
                air_unit(plan, middle - 0.4, base + 0.55, 0.0);
            }
        }
    }
}
