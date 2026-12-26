struct FacadeSettings {
    shown: f32,
    detail: f32,
}

@group(1) @binding(0) var<uniform> facade_settings: FacadeSettings;
@group(1) @binding(1) var facade_materials: texture_2d_array<f32>;
@group(1) @binding(2) var facade_sampler: sampler;

const BALCONY_TOWER: u32 = 1u;
const GLASS_OFFICE: u32 = 2u;
const OLD_LOW_RISE: u32 = 3u;
const HOUSE: u32 = 4u;
const SHED: u32 = 5u;
const RIBBON_TOWER: u32 = 6u;
const DESCRIBED: u32 = 7u;

const PLASTER: i32 = 0;
const SMALL_TILES: i32 = 1;
const METAL_SHEET: i32 = 2;
const BRICK: i32 = 3;
const PAINTED_TILES: i32 = 4;

struct Wall {
    at: vec2<f32>,
    footprint: vec2<f32>,
    ray: vec3<f32>,
    length_m: f32,
    height_m: f32,
    floor_m: f32,
    kind: u32,
    style: u32,
    seed: u32,
    id: u32,
    base: vec3<f32>,
    has_real_color: f32,
    lights: f32,
}

struct Surface {
    albedo: vec3<f32>,
    material: i32,
    material_m: f32,
    glass: f32,
    reflectivity: f32,
    glass_tint: vec3<f32>,
    inside: vec3<f32>,
    glow: vec3<f32>,
}

fn hashed(value: u32) -> u32 {
    let state = value * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn chance(key: u32, salt: u32) -> f32 {
    return f32(hashed(key ^ hashed(salt))) / 4294967295.0;
}

fn covered(x: f32, low: f32, high: f32, footprint: f32) -> f32 {
    let half_width = max(footprint, 0.001) * 0.5;
    return clamp((min(x + half_width, high) - max(x - half_width, low)) / (2.0 * half_width), 0.0, 1.0);
}

fn pulse_integral(x: f32, width: f32, period: f32) -> f32 {
    let cycles = floor(x / period);
    return cycles * width + clamp(x - cycles * period, 0.0, width);
}

fn repeated(x: f32, start: f32, width: f32, period: f32, footprint: f32) -> f32 {
    let f = max(footprint, 0.001);
    let begin = x - start - f * 0.5;
    let sharp = (pulse_integral(begin + f, width, period) - pulse_integral(begin, width, period)) / f;
    return mix(sharp, width / period, clamp(f / period * 2.0 - 1.0, 0.0, 1.0));
}

fn window(x: vec2<f32>, low: vec2<f32>, high: vec2<f32>, cell: vec2<f32>, footprint: vec2<f32>) -> f32 {
    let size = high - low;
    return repeated(x.x, low.x, size.x, cell.x, footprint.x) * repeated(x.y, low.y, size.y, cell.y, footprint.y);
}

fn palette(kind: u32, pick: f32) -> vec3<f32> {
    let slot = u32(pick * 7.99);
    if kind == HOUSE || kind == OLD_LOW_RISE {
        var painted = array<vec3<f32>, 8>(
            vec3<f32>(0.72, 0.70, 0.64), vec3<f32>(0.72, 0.52, 0.22), vec3<f32>(0.62, 0.27, 0.17),
            vec3<f32>(0.30, 0.48, 0.62), vec3<f32>(0.38, 0.55, 0.34), vec3<f32>(0.66, 0.60, 0.45),
            vec3<f32>(0.50, 0.21, 0.11), vec3<f32>(0.62, 0.62, 0.60),
        );
        return painted[slot];
    }
    if kind == SHED {
        var sheet = array<vec3<f32>, 8>(
            vec3<f32>(0.45, 0.47, 0.49), vec3<f32>(0.62, 0.63, 0.62), vec3<f32>(0.14, 0.24, 0.40),
            vec3<f32>(0.20, 0.33, 0.25), vec3<f32>(0.55, 0.50, 0.40), vec3<f32>(0.40, 0.16, 0.10),
            vec3<f32>(0.55, 0.57, 0.58), vec3<f32>(0.32, 0.34, 0.37),
        );
        return sheet[slot];
    }
    var tower = array<vec3<f32>, 8>(
        vec3<f32>(0.76, 0.74, 0.69), vec3<f32>(0.68, 0.58, 0.43), vec3<f32>(0.60, 0.61, 0.62),
        vec3<f32>(0.72, 0.68, 0.58), vec3<f32>(0.46, 0.25, 0.17), vec3<f32>(0.55, 0.45, 0.35),
        vec3<f32>(0.80, 0.79, 0.76), vec3<f32>(0.40, 0.46, 0.54),
    );
    return tower[slot];
}

fn room_interior(point: vec2<f32>, ray: vec3<f32>, size: vec2<f32>, key: u32, lit: f32) -> vec3<f32> {
    let depth = size.y * 1.55;
    let origin = vec3<f32>(point, 0.0);
    let low = vec3<f32>(-0.5 * size, 0.0);
    let high = vec3<f32>(0.5 * size, depth);
    let far = max((low - origin) / ray, (high - origin) / ray);
    var nearest = min(far.x, min(far.y, far.z));
    let hit = origin + ray * nearest;
    let q = (hit - low) / (high - low);

    let seed = chance(key, 1u);
    let seed2 = chance(key, 2u);
    let plaster = mix(mix(vec3<f32>(0.32, 0.26, 0.17), vec3<f32>(0.16, 0.19, 0.22), seed), vec3<f32>(0.49, 0.43, 0.31), seed2 * 0.6);
    var shade = plaster;
    if q.z > 0.998 {
        let door_at = mix(0.22, 0.78, seed);
        let door = abs(q.x - door_at) < 0.085 && q.y < 0.68;
        shade = select(plaster, mix(vec3<f32>(0.10, 0.06, 0.03), vec3<f32>(0.04, 0.04, 0.045), step(0.5, seed2)), door);
        if abs(q.x - (1.0 - door_at)) < 0.08 && abs(q.y - 0.57) < 0.09 {
            shade = vec3<f32>(0.03, 0.04, 0.07);
        }
    } else if q.y > 0.998 {
        let lamp = 1.0 - step(0.15, length(q.xz - vec2<f32>(0.5)));
        shade = mix(mix(plaster, vec3<f32>(1.0), 0.5), vec3<f32>(3.0 * lit + 0.9), lamp);
    } else if q.y < 0.002 {
        let boards = mix(vec3<f32>(0.07, 0.035, 0.015), vec3<f32>(0.14, 0.07, 0.03), seed);
        shade = boards * (1.0 - 0.3 * step(0.94, fract(q.x * 6.0)));
    }
    let edge = smoothstep(vec3<f32>(0.0), vec3<f32>(0.15), q) * smoothstep(vec3<f32>(0.0), vec3<f32>(0.15), 1.0 - q);
    let corner = min(min(max(edge.x, edge.y), max(edge.y, edge.z)), max(edge.x, edge.z));
    shade *= (0.72 + 0.28 * corner) * mix(1.0, 0.42, clamp(hit.z / depth, 0.0, 1.0));

    let sofa_low = vec3<f32>(mix(-0.3, 0.3, seed2) * size.x * 0.5 - 1.0, low.y, depth - 0.95);
    let sofa_high = sofa_low + vec3<f32>(2.0, 0.85, 0.85);
    let a = (sofa_low - origin) / ray;
    let b = (sofa_high - origin) / ray;
    let enter = min(a, b);
    let leave = max(a, b);
    let sofa_at = max(enter.x, max(enter.y, enter.z));
    if sofa_at > 0.0 && sofa_at < nearest && sofa_at < min(leave.x, min(leave.y, leave.z)) {
        nearest = sofa_at;
        shade = mix(vec3<f32>(0.10, 0.06, 0.04), vec3<f32>(0.05, 0.09, 0.14), seed) * (0.6 + 0.4 * f32(enter.y > enter.z));
    }

    let curtain_at = 0.06 / max(ray.z, 0.001);
    let across = (origin.x + ray.x * curtain_at) / size.x + 0.5;
    let left = smoothstep(0.3, 1.0, seed);
    let right = smoothstep(0.3, 1.0, chance(key, 3u));
    if across > 0.0 && across < 1.0 && (across < 0.5 * left * left || across > 1.0 - 0.5 * right * right) {
        let fabric = mix(vec3<f32>(0.58, 0.50, 0.38), palette(HOUSE, chance(key, 4u)), 0.4);
        shade = fabric * mix(0.6, 1.0, fract(across * size.x * 2.5));
    }
    return shade;
}

fn average_interior(key: u32) -> vec3<f32> {
    let seed = chance(key, 1u);
    let plaster = mix(mix(vec3<f32>(0.32, 0.26, 0.17), vec3<f32>(0.16, 0.19, 0.22), seed), vec3<f32>(0.49, 0.43, 0.31), chance(key, 2u) * 0.6);
    return plaster * 0.55;
}

fn room_light(key: u32) -> vec3<f32> {
    let warm = mix(vec3<f32>(1.0, 0.48, 0.07), vec3<f32>(1.0, 0.77, 0.34), chance(key, 5u));
    let cool = mix(vec3<f32>(0.74, 0.81, 1.0), vec3<f32>(0.34, 0.47, 1.0), chance(key, 6u));
    return select(warm, cool, chance(key, 7u) > 0.85);
}

fn lit_share(kind: u32) -> f32 {
    if kind == GLASS_OFFICE {
        return 0.22;
    }
    if kind == SHED {
        return 0.08;
    }
    return 0.34;
}

fn fill_room(surface: ptr<function, Surface>, wall: Wall, cell: vec2<f32>, origin: vec2<f32>) {
    let index = floor((wall.at - origin) / cell);
    let rooms_wide = select(1.0, 2.0, chance(wall.id, u32(index.y) + 11u) > 0.5);
    let room = vec2<f32>(floor(index.x / rooms_wide), index.y);
    let key = hashed(wall.id ^ hashed(u32(room.x + 64.0) * 977u + u32(room.y + 64.0)));
    let size = vec2<f32>(cell.x * rooms_wide, cell.y);
    let point = wall.at - origin - (room + 0.5) * size;
    let share = lit_share(wall.kind);
    let cells = max(wall.footprint.x / cell.x, wall.footprint.y / cell.y);
    let sharp = 1.0 - smoothstep(0.25, 0.6, cells);
    let lit = mix(share, step(1.0 - share, chance(key, 8u)), sharp);
    let light = mix(vec3<f32>(0.95, 0.70, 0.38), room_light(key), sharp);
    var shade = average_interior(key);
    let close = 1.0 - smoothstep(0.05, 0.10, max(wall.footprint.x, wall.footprint.y) / facade_settings.detail);
    if close > 0.0 {
        shade = mix(shade, room_interior(point, wall.ray, size, key, lit * wall.lights), close);
    } else {
        shade = mix(average_interior(wall.id), shade, sharp);
    }
    (*surface).inside = shade;
    (*surface).glow = shade * light * (2.2 * lit * wall.lights);
}

fn bays(wall: Wall, target_m: f32) -> f32 {
    return wall.length_m / max(floor(wall.length_m / target_m + 0.5), 1.0);
}

fn framed(surface: ptr<function, Surface>, wall: Wall, low: vec2<f32>, high: vec2<f32>, cell: vec2<f32>, frame_m: f32, frame: vec3<f32>, mask: f32) {
    let outer = window(wall.at, low, high, cell, wall.footprint) * mask;
    let inner = window(wall.at, low + frame_m, high - frame_m, cell, wall.footprint) * mask;
    let shift = wall.ray.xy / max(wall.ray.z, 0.25) * 0.14;
    let seen = window(wall.at + shift, low + frame_m, high - frame_m, cell, wall.footprint) * mask;
    let pane = min(inner, seen);
    (*surface).albedo = mix((*surface).albedo, frame, outer - inner);
    (*surface).albedo = mix((*surface).albedo, frame * 0.45, inner - pane);
    (*surface).glass = max((*surface).glass, pane);
}

fn balcony_tower(surface: ptr<function, Surface>, wall: Wall, upper: f32) {
    let cell = vec2<f32>(bays(wall, 3.4), wall.floor_m);
    let column = u32(floor(wall.at.x / cell.x) + 64.0);
    let pattern = u32(chance(wall.seed, 20u) * 2.99);
    let is_balcony = select(select(column % 2u == 0u, column % 3u != 1u, pattern == 1u), true, pattern == 2u);
    let soft = smoothstep(0.3, 0.7, wall.footprint.x / cell.x);
    let share = select(select(0.5, 0.66, pattern == 1u), 1.0, pattern == 2u);
    let balcony = mix(f32(is_balcony), share, soft);
    let tiles = chance(wall.seed, 21u);
    (*surface).material = select(PLASTER, SMALL_TILES, tiles > 0.45);
    (*surface).material_m = select(2.5, 1.0, tiles > 0.45);
    let trim = mix(vec3<f32>(0.72, 0.71, 0.68), wall.base * 0.55, step(0.6, chance(wall.seed, 22u)));
    let frame = mix(vec3<f32>(0.75), vec3<f32>(0.06), step(0.6, chance(wall.seed, 23u)));

    var sash = *surface;
    framed(&sash, wall, vec2<f32>(cell.x * 0.2, 0.95), vec2<f32>(cell.x * 0.8, wall.floor_m - 0.45), cell, 0.06, frame, upper);

    var porch = *surface;
    let recess = wall.ray.xy / max(wall.ray.z, 0.2) * 1.1;
    let behind = wall.at + recess;
    let opening = window(wall.at, vec2<f32>(0.18, 0.0), vec2<f32>(cell.x - 0.18, wall.floor_m - 0.22), cell, wall.footprint) * upper;
    let door = window(behind, vec2<f32>(0.55, 0.05), vec2<f32>(cell.x - 0.55, wall.floor_m - 0.6), cell, wall.footprint);
    let under_slab = smoothstep(wall.floor_m - 0.9, wall.floor_m - 0.2, fract(behind.y / wall.floor_m) * wall.floor_m);
    let inner_wall = wall.base * mix(0.55, 0.3, under_slab);
    porch.albedo = mix(porch.albedo, inner_wall, opening);
    porch.glass = door * opening;
    let rail_band = repeated(wall.at.y, 0.12, 0.95, wall.floor_m, wall.footprint.y) * opening;
    let glass_rail = chance(wall.seed, 24u) > 0.45;
    if glass_rail {
        porch.albedo = mix(porch.albedo, vec3<f32>(0.16, 0.30, 0.32), rail_band * 0.6);
        porch.glass *= 1.0 - rail_band * 0.45;
    } else {
        let bars = repeated(wall.at.x, 0.0, 0.035, 0.14, wall.footprint.x);
        porch.albedo = mix(porch.albedo, frame, rail_band * bars);
        porch.glass *= 1.0 - rail_band * bars;
    }
    let handrail = repeated(wall.at.y, 1.05, 0.07, wall.floor_m, wall.footprint.y) * opening;
    let slab = repeated(wall.at.y, -0.06, 0.2, wall.floor_m, wall.footprint.y) * upper;
    porch.albedo = mix(porch.albedo, frame, handrail);
    porch.albedo = mix(porch.albedo, trim, slab);
    porch.glass *= (1.0 - handrail) * (1.0 - slab);

    (*surface).albedo = mix(sash.albedo, porch.albedo, balcony);
    (*surface).glass = mix(sash.glass, porch.glass, balcony);
    fill_room(surface, wall, cell, vec2<f32>(0.0));
}

fn glass_office(surface: ptr<function, Surface>, wall: Wall, upper: f32) {
    let cell = vec2<f32>(bays(wall, 1.5), wall.floor_m);
    let tint = u32(chance(wall.seed, 30u) * 3.99);
    var tints = array<vec3<f32>, 4>(
        vec3<f32>(0.45, 0.72, 0.95), vec3<f32>(0.45, 0.85, 0.72),
        vec3<f32>(0.85, 0.82, 0.78), vec3<f32>(0.95, 0.72, 0.50),
    );
    let frame = mix(vec3<f32>(0.55, 0.57, 0.60), vec3<f32>(0.05, 0.06, 0.07), step(0.5, chance(wall.seed, 31u)));
    (*surface).albedo = mix((*surface).albedo, frame, upper);
    let spandrel = repeated(wall.at.y, 0.0, 0.75, wall.floor_m, wall.footprint.y) * upper;
    let pane = window(wall.at, vec2<f32>(0.04, 0.8), vec2<f32>(cell.x - 0.04, wall.floor_m - 0.04), cell, wall.footprint) * upper;
    (*surface).albedo = mix((*surface).albedo, tints[tint] * 0.10, spandrel);
    (*surface).glass = max(pane, spandrel * 0.6);
    (*surface).glass_tint = tints[tint];
    (*surface).reflectivity = 0.32;
    fill_room(surface, wall, cell, vec2<f32>(0.0));
}

fn old_low_rise(surface: ptr<function, Surface>, wall: Wall, upper: f32) {
    let cell = vec2<f32>(bays(wall, 2.3), wall.floor_m);
    if wall.has_real_color < 0.5 && chance(wall.seed, 40u) > 0.75 {
        (*surface).material = PAINTED_TILES;
        (*surface).material_m = 0.9;
    }
    let trim = mix(vec3<f32>(0.78, 0.76, 0.70), vec3<f32>(0.28, 0.14, 0.07), step(0.7, chance(wall.seed, 41u)));
    let width = min(1.15, cell.x * 0.6);
    let left = (cell.x - width) * 0.5;
    let low = vec2<f32>(left, 0.75);
    let high = vec2<f32>(left + width, wall.floor_m - 0.45);
    framed(surface, wall, low, high, cell, 0.11, trim, upper);
    let bar = window(wall.at, vec2<f32>(cell.x * 0.5 - 0.03, low.y), vec2<f32>(cell.x * 0.5 + 0.03, high.y), cell, wall.footprint) * upper;
    let cornice = repeated(wall.at.y, -0.08, 0.16, wall.floor_m, wall.footprint.y) * upper;
    let sill = window(wall.at, vec2<f32>(left - 0.1, 0.66), vec2<f32>(left + width + 0.1, 0.76), cell, wall.footprint) * upper;
    (*surface).albedo = mix((*surface).albedo, trim, max(cornice, max(sill, bar)));
    (*surface).glass *= (1.0 - bar) * (1.0 - cornice);
    fill_room(surface, wall, cell, vec2<f32>(0.0));
}

fn house(surface: ptr<function, Surface>, wall: Wall, upper: f32) {
    let cell = vec2<f32>(bays(wall, 3.0), wall.floor_m);
    let trim = mix(vec3<f32>(0.80, 0.78, 0.72), vec3<f32>(0.22, 0.11, 0.05), step(0.55, chance(wall.seed, 50u)));
    let width = min(1.3, cell.x * 0.6);
    let left = (cell.x - width) * 0.5;
    let low = vec2<f32>(left, 0.95);
    let high = vec2<f32>(left + width, min(2.15, wall.floor_m - 0.4));
    let column = floor(wall.at.x / cell.x);
    let door_column = floor(chance(wall.id, 51u) * floor(wall.length_m / cell.x + 0.5));
    let is_door = column == door_column && wall.at.y < wall.floor_m;
    let below_roof = covered(wall.at.y, 0.0, wall.height_m, wall.footprint.y);
    let soft = smoothstep(0.3, 0.7, wall.footprint.x / cell.x);
    let blank = mix(f32(chance(wall.id, u32(column + 64.0)) > 0.8), 0.2, soft);
    framed(surface, wall, low, high, cell, 0.07, trim, below_roof * (1.0 - blank) * (1.0 - f32(is_door) * (1.0 - soft)));
    if chance(wall.seed, 52u) > 0.4 {
        let bars = repeated(wall.at.x, 0.0, 0.025, 0.16, wall.footprint.x) * (*surface).glass;
        (*surface).albedo = mix((*surface).albedo, vec3<f32>(0.04), bars);
        (*surface).glass -= bars;
    }
    if is_door {
        let local = wall.at.x - column * cell.x;
        let door = covered(local, cell.x * 0.5 - 0.5, cell.x * 0.5 + 0.5, wall.footprint.x)
            * covered(wall.at.y, 0.0, 2.15, wall.footprint.y) * (1.0 - soft);
        let paint = palette(HOUSE, chance(wall.id, 53u)) * 0.45;
        (*surface).albedo = mix((*surface).albedo, paint, door);
        (*surface).glass *= 1.0 - door;
    }
    let base = covered(wall.at.y, -5.0, 0.45, wall.footprint.y);
    (*surface).albedo = mix((*surface).albedo, wall.base * 0.45, base);
    let eaves = covered(wall.at.y, wall.height_m - 0.22, wall.height_m + 1.0, wall.footprint.y);
    (*surface).albedo = mix((*surface).albedo, trim, eaves);
    fill_room(surface, wall, cell, vec2<f32>(0.0));
}

fn shed(surface: ptr<function, Surface>, wall: Wall) {
    let is_brick = wall.has_real_color < 0.5 && chance(wall.seed, 60u) > 0.75;
    (*surface).material = select(METAL_SHEET, BRICK, is_brick);
    (*surface).material_m = select(2.2, 1.8, is_brick);
    if is_brick {
        (*surface).albedo = vec3<f32>(0.40, 0.17, 0.09);
    }
    let cell = vec2<f32>(bays(wall, 5.0), wall.height_m);
    let top = wall.height_m - 0.7;
    let strip = window(wall.at, vec2<f32>(0.6, top - 0.7), vec2<f32>(cell.x - 0.6, top), cell, wall.footprint)
        * covered(wall.at.y, 0.0, wall.height_m, wall.footprint.y) * step(3.5, wall.height_m);
    (*surface).glass = strip;
    let gate_cell = vec2<f32>(bays(wall, 11.0), wall.height_m);
    let gate_top = min(4.2, wall.height_m * 0.75);
    let gate = window(wall.at, vec2<f32>(gate_cell.x * 0.5 - 2.0, 0.0), vec2<f32>(gate_cell.x * 0.5 + 2.0, gate_top), gate_cell, wall.footprint)
        * covered(wall.at.y, 0.0, gate_top, wall.footprint.y) * step(6.0, wall.length_m);
    let ribs = repeated(wall.at.y, 0.0, 0.05, 0.22, wall.footprint.y);
    (*surface).albedo = mix((*surface).albedo, vec3<f32>(0.20, 0.22, 0.24) * (1.0 - 0.45 * ribs), gate);
    (*surface).glass *= 1.0 - gate;
    fill_room(surface, wall, cell, vec2<f32>(0.0));
}

fn ribbon_tower(surface: ptr<function, Surface>, wall: Wall, upper: f32) {
    let cell = vec2<f32>(bays(wall, 2.6), wall.floor_m);
    let tiled = vec3<f32>(0.16, 0.34, 0.45);
    let band = repeated(wall.at.y, 0.0, 0.95, wall.floor_m, wall.footprint.y) * upper;
    let accent = select(wall.base * 0.6, mix(tiled, palette(HOUSE, chance(wall.seed, 70u)), 0.35), wall.has_real_color < 0.5);
    (*surface).material = SMALL_TILES;
    (*surface).material_m = 1.0;
    (*surface).albedo = mix((*surface).albedo, accent, band);
    let margin = min(0.9, wall.length_m * 0.12);
    let ends = covered(wall.at.x, margin, wall.length_m - margin, wall.footprint.x);
    let frame = vec3<f32>(0.62, 0.63, 0.64);
    framed(surface, wall, vec2<f32>(0.0, 0.98), vec2<f32>(cell.x, wall.floor_m - 0.35), cell, 0.05, frame, upper * ends);
    let unit = window(wall.at, vec2<f32>(cell.x * 0.62, 0.38), vec2<f32>(cell.x * 0.62 + 0.75, 0.88), cell, wall.footprint) * upper * ends;
    let has_units = smoothstep(0.3, 0.7, wall.footprint.x / cell.x);
    let column = floor(wall.at.x / cell.x);
    let level = floor(wall.at.y / wall.floor_m);
    let placed = mix(f32(chance(wall.id, u32(column + 64.0) * 131u + u32(level + 64.0)) > 0.6), 0.4, has_units);
    (*surface).albedo = mix((*surface).albedo, vec3<f32>(0.55, 0.56, 0.55), unit * placed);
    fill_room(surface, wall, cell, vec2<f32>(0.0));
}

fn ground_floor(surface: ptr<function, Surface>, wall: Wall, mask: f32) {
    let is_shop = wall.kind == OLD_LOW_RISE;
    let cell = vec2<f32>(bays(wall, select(4.2, 3.4, is_shop)), wall.floor_m);
    var front = *surface;
    front.glass = 0.0;
    front.albedo = wall.base * 0.6;
    if wall.kind == GLASS_OFFICE {
        front.albedo = vec3<f32>(0.10, 0.10, 0.11);
    }
    let column = floor(wall.at.x / cell.x);
    let soft = smoothstep(0.3, 0.7, wall.footprint.x / cell.x);
    let opening = window(wall.at, vec2<f32>(0.25, 0.0), vec2<f32>(cell.x - 0.25, wall.floor_m - 0.55), cell, wall.footprint);
    let key = hashed(wall.id ^ u32(column + 640.0));
    if is_shop {
        let closed = mix(f32(chance(key, 80u) > 0.6), 0.4, soft);
        let slats = repeated(wall.at.y, 0.0, 0.04, 0.13, wall.footprint.y);
        front.albedo = mix(front.albedo, vec3<f32>(0.22, 0.23, 0.25) * (1.0 - 0.5 * slats), opening * closed);
        front.glass = opening * (1.0 - closed);
        let sign = window(wall.at, vec2<f32>(0.2, wall.floor_m - 0.55), vec2<f32>(cell.x - 0.2, wall.floor_m - 0.08), cell, wall.footprint);
        let paint = mix(palette(HOUSE, chance(key, 81u)), palette(HOUSE, chance(wall.id, 81u)), soft);
        front.albedo = mix(front.albedo, paint * 0.8, sign);
    } else {
        let mullion = repeated(wall.at.x, 0.0, 0.07, 1.4, wall.footprint.x);
        front.albedo = mix(front.albedo, wall.base * 0.3, opening * mullion);
        front.glass = opening * (1.0 - mullion);
    }
    var inside = front;
    fill_room(&inside, wall, cell, vec2<f32>(0.0));
    (*surface).albedo = mix((*surface).albedo, front.albedo, mask);
    (*surface).glass = mix((*surface).glass, front.glass, mask);
    if mask > 0.5 {
        (*surface).inside = inside.inside;
        (*surface).glow = inside.glow * 0.7;
        (*surface).material = PLASTER;
        (*surface).material_m = 2.5;
    }
}

fn facade(wall: Wall) -> Surface {
    var surface = Surface(wall.base, PLASTER, 2.5, 0.0, 0.20, vec3<f32>(0.75, 0.85, 0.95), vec3<f32>(0.0), vec3<f32>(0.0));
    if wall.length_m < 1.5 {
        return surface;
    }
    if wall.kind == DESCRIBED {
        return described(surface, wall);
    }
    let first = select(0.0, wall.floor_m, wall.kind != HOUSE && wall.kind != SHED);
    let upper = covered(wall.at.y, first, wall.height_m - 0.15, wall.footprint.y);
    switch wall.kind {
        case BALCONY_TOWER: {
            balcony_tower(&surface, wall, upper);
        }
        case GLASS_OFFICE: {
            glass_office(&surface, wall, upper);
        }
        case OLD_LOW_RISE: {
            old_low_rise(&surface, wall, upper);
        }
        case HOUSE: {
            house(&surface, wall, upper);
        }
        case SHED: {
            shed(&surface, wall);
        }
        default: {
            ribbon_tower(&surface, wall, upper);
        }
    }
    if first > 0.0 {
        ground_floor(&surface, wall, covered(wall.at.y, -5.0, first, wall.footprint.y));
    }
    let parapet = covered(wall.at.y, wall.height_m - 0.15, wall.height_m + 1.0, wall.footprint.y);
    surface.albedo = mix(surface.albedo, wall.base * 0.8, parapet);
    surface.glass *= 1.0 - parapet;
    return surface;
}

fn reflected_sky(direction: vec3<f32>, up: vec3<f32>, daylight: f32) -> vec3<f32> {
    let height = dot(direction, up);
    let sky = mix(globals.haze_color, vec3<f32>(0.14, 0.31, 0.62), smoothstep(0.0, 0.55, height));
    let side = direction - up * height;
    let turn = atan2(side.x + side.z, side.y) * 9.0;
    let skyline = 0.10 + 0.09 * sin(turn) * sin(turn * 2.7 + 1.3);
    let city = vec3<f32>(0.11, 0.11, 0.10);
    let seen = mix(city, sky, smoothstep(skyline - 0.05, skyline + 0.05, height));
    return seen * mix(0.04, 1.0, daylight);
}
