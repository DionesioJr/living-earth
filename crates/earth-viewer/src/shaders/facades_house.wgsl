const FRONT_ROLE: u32 = 0u;
const SIDE_ROLE: u32 = 1u;
const BACK_ROLE: u32 = 2u;
const BLIND_ROLE: u32 = 3u;
const SHOP_ROLE: u32 = 4u;
const GATE_ROLE: u32 = 6u;
const ROOF_ROLE: u32 = 7u;

const CERAMIC_FINISH: u32 = 1u;
const BRICK_FINISH: u32 = 2u;
const COLONIAL_FINISH: u32 = 3u;

fn house_role(data: u32) -> u32 {
    return (data >> 3u) & 7u;
}

fn is_house_roof(data: u32) -> bool {
    return (data & 7u) == HOUSE && house_role(data) == ROOF_ROLE;
}

fn house_roof(surface: ptr<function, Surface>, wall: Wall, covering: u32) {
    if covering == 2u {
        (*surface).material_m = 3.0;
        return;
    }
    let is_clay = covering == 0u;
    let period = select(0.18, 0.26, is_clay);
    let groove = repeated(wall.at.x, 0.0, period * 0.35, period, wall.footprint.x);
    let ridge = repeated(wall.at.x, period * 0.45, period * 0.2, period, wall.footprint.x);
    let course = repeated(wall.at.y, 0.0, 0.015, select(0.45, 0.09, is_clay), wall.footprint.y);
    (*surface).albedo *= 1.0 - select(0.22, 0.38, is_clay) * groove + 0.14 * ridge - 0.25 * course;
}

fn finished(surface: ptr<function, Surface>, wall: Wall, finish: u32) {
    if finish == CERAMIC_FINISH {
        (*surface).material = SMALL_TILES;
        (*surface).material_m = 0.9;
    } else if finish == BRICK_FINISH {
        (*surface).material = BRICK;
        (*surface).material_m = 1.6;
        let frame_at = repeated(wall.at.x, -0.09, 0.18, max(bays(wall, 3.2), 1.0), wall.footprint.x);
        let beam = repeated(wall.at.y, -0.18, 0.18, 2.9, wall.footprint.y);
        (*surface).albedo = mix((*surface).albedo, vec3<f32>(0.33, 0.31, 0.28), max(frame_at, beam));
    }
}

fn eave_and_footing(surface: ptr<function, Surface>, wall: Wall, trim: vec3<f32>) {
    let coping = covered(wall.at.y, wall.height_m - 0.12, wall.height_m + 0.02, wall.footprint.y);
    (*surface).albedo = mix((*surface).albedo, trim, coping);
    (*surface).glass *= 1.0 - coping;
    let footing = covered(wall.at.y, -5.0, 0.22, wall.footprint.y);
    (*surface).albedo = mix((*surface).albedo, (*surface).albedo * 0.5, footing);
    (*surface).glass *= 1.0 - footing;
}

fn barred(surface: ptr<function, Surface>, wall: Wall, frame: vec3<f32>) {
    let bars = max(
        repeated(wall.at.x, 0.0, 0.025, 0.15, wall.footprint.x),
        repeated(wall.at.y, 0.0, 0.025, 0.42, wall.footprint.y),
    ) * (*surface).glass;
    (*surface).albedo = mix((*surface).albedo, frame, bars);
    (*surface).glass -= bars;
}

fn house_front(surface: ptr<function, Surface>, wall: Wall, floors: f32, is_shop: bool) {
    let storey = max(wall.height_m / floors, 2.4);
    let count = max(floor(wall.length_m / 2.2 + 0.5), 1.0);
    let cell = vec2<f32>(wall.length_m / count, storey);
    let column = floor(wall.at.x / cell.x);
    let level = floor(wall.at.y / storey);
    let local = vec2<f32>(wall.at.x - (column + 0.5) * cell.x, wall.at.y - level * storey);
    let footprint = wall.footprint;
    let inside = covered(wall.at.y, 0.0, min(floors * storey, wall.height_m) - 0.1, footprint.y);
    let far = smoothstep(0.25, 0.6, footprint.x / cell.x);
    let white = vec3<f32>(0.78, 0.77, 0.72);
    let wood = vec3<f32>(0.16, 0.075, 0.03);
    let dark = vec3<f32>(0.05, 0.05, 0.055);
    let trim = select(white, wood, chance(wall.seed, 50u) > 0.6);
    let door_column = floor(chance(wall.id, 51u) * count);
    let is_ground = level < 0.5;
    if is_shop && is_ground {
        let opening = window(wall.at, vec2<f32>(0.18, 0.0), vec2<f32>(cell.x - 0.18, storey - 0.65), cell, footprint) * inside;
        let shutter = mix(f32(chance(wall.id, u32(column + 64.0)) > 0.55), 0.45, far);
        let slats = repeated(wall.at.y, 0.0, 0.035, 0.12, footprint.y);
        (*surface).albedo = mix((*surface).albedo, vec3<f32>(0.25, 0.26, 0.28) * (1.0 - 0.45 * slats), opening * shutter);
        (*surface).albedo = mix((*surface).albedo, dark, opening * (1.0 - shutter));
        (*surface).glass = opening * (1.0 - shutter) * 0.7;
        let board = covered(wall.at.y, storey - 0.6, storey - 0.05, footprint.y)
            * covered(wall.at.x, 0.12, wall.length_m - 0.12, footprint.x);
        let paint = palette(HOUSE, chance(wall.id, 81u)) * 0.85;
        let letters = repeated(local.x, 0.0, 0.16, 0.26, footprint.x)
            * covered(local.y, storey - 0.45, storey - 0.2, footprint.y)
            * covered(local.x, -cell.x * 0.32, cell.x * 0.32, footprint.x);
        (*surface).albedo = mix((*surface).albedo, mix(paint, white, letters * (1.0 - far)), board);
        (*surface).glass *= 1.0 - board;
    } else {
        let is_door = is_ground && column == door_column;
        let is_garage = is_ground && !is_door && count >= 3.0 && column == (door_column + 1.0) % count && chance(wall.id, 52u) > 0.45;
        let half = min(0.62, cell.x * 0.33);
        let low = vec2<f32>(cell.x * 0.5 - half, 1.0);
        let high = vec2<f32>(cell.x * 0.5 + half, min(2.2, storey - 0.35));
        let plain_window = (1.0 - f32(is_door || is_garage) * (1.0 - far)) * inside * f32(wall.length_m > 1.9);
        framed(surface, wall, low, high, cell, 0.07, trim, plain_window);
        if is_ground && chance(wall.seed, 53u) > 0.25 {
            barred(surface, wall, dark);
        } else {
            let key = hashed(wall.id ^ hashed(u32(max(column, 0.0)) * 977u + u32(max(level, 0.0)) + 3u));
            lowered_shutter(surface, wall, low, high, cell, key, trim, plain_window);
            let mullion = repeated(wall.at.x, cell.x * 0.5 - 0.025, 0.05, cell.x, footprint.x) * (*surface).glass;
            (*surface).albedo = mix((*surface).albedo, trim, mullion);
            (*surface).glass -= mullion;
        }
        let near = 1.0 - far;
        if is_door {
            let leaf = covered(local.x, -0.46, 0.46, footprint.x) * covered(local.y, 0.0, 2.15, footprint.y) * near;
            let edge = covered(local.x, -0.54, 0.54, footprint.x) * covered(local.y, 0.0, 2.23, footprint.y) * near;
            let paint = select(palette(HOUSE, chance(wall.id, 54u)) * 0.5, wood, chance(wall.id, 55u) > 0.5);
            (*surface).albedo = mix((*surface).albedo, trim, edge);
            (*surface).albedo = mix((*surface).albedo, paint * (1.0 - 0.25 * repeated(local.y, 0.2, 0.05, 0.5, footprint.y)), leaf);
            (*surface).glass *= 1.0 - edge;
            let inset = vec2<f32>(abs(abs(local.x) - 0.23), min(abs(local.y - 0.55), abs(local.y - 1.55)));
            let panel = covered(inset.x, -1.0, 0.14, footprint.x) * covered(inset.y, -1.0, 0.34, footprint.y) * leaf;
            let core = covered(inset.x, -1.0, 0.105, footprint.x) * covered(inset.y, -1.0, 0.305, footprint.y) * leaf;
            (*surface).albedo = mix((*surface).albedo, paint * 0.45, panel - core);
            (*surface).albedo = mix((*surface).albedo, paint * 1.4 + 0.012, core);
            let lamp = covered(local.x, 0.62, 0.74, footprint.x) * covered(local.y, 1.95, 2.17, footprint.y) * near;
            (*surface).albedo = mix((*surface).albedo, white, lamp);
            (*surface).lamp = vec3<f32>(2.2, 1.35, 0.55) * lamp;
        }
        if is_garage {
            let leaf = covered(local.x, -cell.x * 0.5 + 0.1, cell.x * 0.5 - 0.1, footprint.x)
                * covered(local.y, 0.0, 2.3, footprint.y) * near;
            let ribs = repeated(local.x, 0.0, 0.04, 0.14, footprint.x);
            let paint = mix(vec3<f32>(0.14, 0.17, 0.2), palette(HOUSE, chance(wall.id, 56u)) * 0.55, step(0.5, chance(wall.id, 57u)));
            (*surface).albedo = mix((*surface).albedo, paint * (1.0 - 0.4 * ribs), leaf);
            (*surface).glass *= 1.0 - leaf;
        }
    }
    if floors > 1.0 {
        let slab = repeated(wall.at.y, -0.07, 0.17, storey, footprint.y) * covered(wall.at.y, storey - 0.2, wall.height_m - 0.2, footprint.y);
        (*surface).albedo = mix((*surface).albedo, trim, slab);
        (*surface).glass *= 1.0 - slab;
        if chance(wall.seed, 58u) > 0.6 && !is_ground {
            let rail = covered(local.y, 0.08, 1.0, footprint.y) * repeated(wall.at.x, 0.0, 0.035, 0.13, footprint.x) * inside;
            (*surface).albedo = mix((*surface).albedo, dark, rail);
            (*surface).glass *= 1.0 - rail;
        }
    }
    fill_room(surface, wall, cell, vec2<f32>(0.0));
}

fn colonial_front(surface: ptr<function, Surface>, wall: Wall, floors: f32) {
    let storey = max((wall.height_m - 0.6) / floors, 2.4);
    let count = max(floor(wall.length_m / 1.7 + 0.5), 1.0);
    let cell = vec2<f32>(wall.length_m / count, storey);
    let footprint = wall.footprint;
    let column = floor(wall.at.x / cell.x);
    let local = vec2<f32>(wall.at.x - (column + 0.5) * cell.x, wall.at.y - floor(wall.at.y / storey) * storey);
    let inside = covered(wall.at.y, 0.0, floors * storey, footprint.y) * f32(wall.length_m > 1.8);
    let white = vec3<f32>(0.80, 0.79, 0.75);
    let is_door = column == floor(chance(wall.id, 51u) * count) && wall.at.y < storey;
    let half = min(0.46, cell.x * 0.3);
    let sill = select(0.75, 0.05, is_door);
    let top = min(2.55, storey - 0.3);
    let surround = covered(local.x, -half - 0.13, half + 0.13, footprint.x) * covered(local.y, sill - 0.12, top + 0.16, footprint.y) * inside;
    let opening = covered(local.x, -half, half, footprint.x) * covered(local.y, sill, top, footprint.y) * inside;
    let paints = array<vec3<f32>, 4>(white, vec3<f32>(0.05, 0.16, 0.1), vec3<f32>(0.04, 0.1, 0.24), vec3<f32>(0.2, 0.07, 0.03));
    var leaves = paints;
    let leaf = leaves[u32(chance(wall.id, 52u) * 3.99)];
    let slats = repeated(local.y, 0.0, 0.03, 0.1, footprint.y);
    let split = covered(local.x, -0.02, 0.02, footprint.x);
    let fanlight = covered(local.y, top - 0.45, top, footprint.y);
    (*surface).albedo = mix((*surface).albedo, white, surround);
    (*surface).albedo = mix((*surface).albedo, leaf * (1.0 - 0.3 * slats) * (1.0 - 0.5 * split), opening * (1.0 - fanlight));
    let tall = top - 0.49 - sill;
    let rise = (local.y - sill) / max(tall, 0.1);
    let row = min(abs(rise - 0.21) - 0.13, abs(rise - 0.67) - 0.27) * tall;
    let beside = abs(abs(local.x) - half * 0.5) - (half * 0.5 - 0.09);
    let edge = max(row, beside);
    let blur = max(footprint.x, 0.004);
    let panel = (1.0 - smoothstep(-blur, blur, edge)) * opening * (1.0 - fanlight);
    let core = (1.0 - smoothstep(-blur, blur, edge + 0.035)) * opening * (1.0 - fanlight);
    (*surface).albedo = mix((*surface).albedo, leaf * 0.4, panel - core);
    (*surface).albedo = mix((*surface).albedo, leaf * 1.45 + 0.012, core);
    let bars = repeated(local.x, 0.0, 0.02, 0.11, footprint.x);
    (*surface).albedo = mix((*surface).albedo, mix(vec3<f32>(0.06), white, bars), opening * fanlight);
    (*surface).glass = opening * fanlight * (1.0 - bars) * 0.6;
    let cornice = covered(wall.at.y, floors * storey, floors * storey + 0.2, footprint.y);
    let coping = covered(wall.at.y, wall.height_m - 0.12, wall.height_m + 0.02, footprint.y);
    let base = covered(wall.at.y, -5.0, 0.4, footprint.y) * (1.0 - surround);
    (*surface).albedo = mix((*surface).albedo, white, max(cornice, coping));
    (*surface).albedo = mix((*surface).albedo, white * 0.7, base);
    fill_room(surface, wall, cell, vec2<f32>(0.0));
}

fn house_openings(surface: ptr<function, Surface>, wall: Wall, floors: f32, share: f32) {
    let storey = max(wall.height_m / floors, 2.4);
    let count = max(floor(wall.length_m / 3.0 + 0.5), 1.0);
    let cell = vec2<f32>(wall.length_m / count, storey);
    let column = floor(wall.at.x / cell.x);
    let level = floor(wall.at.y / storey);
    let soft = smoothstep(0.3, 0.7, wall.footprint.x / cell.x);
    let placed = mix(f32(chance(wall.id, u32(column + 64.0) * 31u + u32(level + 64.0)) < share), share, soft);
    let inside = covered(wall.at.y, 0.0, min(floors * storey, wall.height_m) - 0.1, wall.footprint.y);
    let half = min(0.45, cell.x * 0.3);
    let low = vec2<f32>(cell.x * 0.5 - half, 1.25);
    let high = vec2<f32>(cell.x * 0.5 + half, min(2.1, storey - 0.4));
    framed(surface, wall, low, high, cell, 0.06, vec3<f32>(0.45, 0.45, 0.44), placed * inside);
    fill_room(surface, wall, cell, vec2<f32>(0.0));
}

fn house_wall(start: Surface, wall: Wall, data: u32) -> Surface {
    var surface = start;
    let role = house_role(data);
    let finish = (data >> 6u) & 3u;
    let floors = f32(((data >> 8u) & 3u) + 1u);
    if is_yard_surface(role, finish) {
        return yard_surface(surface, wall, role, (data >> 8u) & 3u, finish);
    }
    if role == ROOF_ROLE {
        house_roof(&surface, wall, finish);
        return surface;
    }
    if role == GATE_ROLE {
        let gaps = repeated(wall.at.x, 0.0, 0.07, 0.15, wall.footprint.x) * covered(wall.at.y, 0.2, wall.height_m - 0.2, wall.footprint.y);
        surface.albedo = mix(surface.albedo, surface.albedo * 0.25, gaps);
        surface.material = METAL_SHEET;
        eave_and_footing(&surface, wall, wall.base * 0.6);
        return surface;
    }
    if role == FRONT_ROLE && finish == COLONIAL_FINISH {
        colonial_front(&surface, wall, floors);
        return surface;
    }
    finished(&surface, wall, finish);
    if wall.length_m >= 1.5 && wall.height_m >= 2.0 {
        if role == FRONT_ROLE || role == SHOP_ROLE {
            house_front(&surface, wall, floors, role == SHOP_ROLE);
        } else if role == SIDE_ROLE {
            house_openings(&surface, wall, floors, 0.35);
        } else if role == BACK_ROLE {
            house_openings(&surface, wall, floors, 0.55);
        }
    }
    let trim = select(wall.base * 0.75, vec3<f32>(0.72, 0.7, 0.66), role == FRONT_ROLE);
    eave_and_footing(&surface, wall, trim);
    return surface;
}
