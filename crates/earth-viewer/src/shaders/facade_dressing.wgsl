const WOOD_PAINT: vec3<f32> = vec3<f32>(0.16, 0.075, 0.03);

fn window_key(id: u32, place: vec2<f32>) -> u32 {
    return hashed(id ^ hashed(u32(max(place.x, 0.0)) * 977u + u32(max(place.y, 0.0)) + 17u));
}

fn cover(surface: ptr<function, Surface>, paint: vec3<f32>, share: f32) {
    (*surface).albedo = mix((*surface).albedo, paint, share);
    (*surface).glass *= 1.0 - share;
}

fn lowered_shutter(surface: ptr<function, Surface>, wall: Wall, low: vec2<f32>, high: vec2<f32>, cell: vec2<f32>, key: u32, paint: vec3<f32>, mask: f32) {
    let soft = smoothstep(0.35, 0.8, max(wall.footprint.x, wall.footprint.y) / (high.x - low.x));
    let local = wall.at - floor(wall.at / cell) * cell;
    let pane = window(wall.at, low, high, cell, wall.footprint) * mask;
    let drop = (high.y - low.y) * (0.15 + 0.7 * chance(key, 202u));
    let shut = covered(local.y, high.y - drop, high.y + 0.02, wall.footprint.y) * f32(chance(key, 201u) < 0.3);
    let slats = repeated(wall.at.y, 0.0, 0.02, 0.09, wall.footprint.y);
    cover(surface, paint * (1.0 - 0.3 * slats), pane * mix(shut, 0.16, soft));
}

fn louvre_panel(surface: ptr<function, Surface>, wall: Wall, low: vec2<f32>, high: vec2<f32>, cell: vec2<f32>, key: u32, mask: f32) {
    let width = (high.x - low.x) * 0.3;
    let left = select(high.x - width, low.x, chance(key, 205u) > 0.5);
    let soft = smoothstep(0.35, 0.8, wall.footprint.x / width);
    let panel = window(wall.at, vec2<f32>(left, low.y), vec2<f32>(left + width, high.y), cell, wall.footprint) * mask;
    let slats = repeated(wall.at.x, 0.0, 0.055, 0.11, wall.footprint.x);
    cover(surface, WOOD_PAINT * mix(0.45 + 0.9 * slats, 1.0, soft), panel);
}

fn balcony_things(porch: ptr<function, Surface>, wall: Wall, cell: vec2<f32>, key: u32, upper: f32) {
    let soft = smoothstep(0.25, 0.7, max(wall.footprint.x, wall.footprint.y));
    let local = wall.at - floor(wall.at / cell) * cell;
    let flipped = chance(key, 213u) > 0.5;
    let across = select(local.x, cell.x - local.x, flipped);
    let green = vec3<f32>(0.05, 0.13, 0.03) * (0.6 + 0.8 * value_noise(wall.at * 9.0));
    let tall = 0.6 + 0.5 * chance(key, 211u);
    let plant = covered(across, 0.34, 0.82, wall.footprint.x) * covered(local.y, 0.14, 0.14 + tall, wall.footprint.y);
    cover(porch, green, plant * mix(f32(chance(key, 214u) < 0.5), 0.5, soft) * upper);
    let fabric = select(vec3<f32>(0.68, 0.67, 0.64), palette(HOUSE, chance(key, 230u)), fract(local.x * 1.7) > 0.5);
    let washing = covered(local.x, 0.5, cell.x - 0.5, wall.footprint.x) * covered(local.y, 1.2, 1.85, wall.footprint.y) * (1.0 - repeated(local.x, 0.45, 0.14, 0.6, wall.footprint.x));
    cover(porch, fabric, washing * f32(chance(key, 219u) < 0.14) * (1.0 - soft) * upper);
    let unit = covered(across, 0.25, 1.05, wall.footprint.x) * covered(local.y, wall.floor_m - 0.9, wall.floor_m - 0.34, wall.footprint.y);
    cover(porch, vec3<f32>(0.62, 0.63, 0.62), unit * f32(chance(key, 241u) < 0.3) * (1.0 - soft) * upper);
}
