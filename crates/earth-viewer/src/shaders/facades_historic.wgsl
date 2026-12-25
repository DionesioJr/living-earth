fn old_paint(pick: f32) -> vec3<f32> {
    var paints = array<vec3<f32>, 8>(
        vec3<f32>(0.72, 0.45, 0.09), vec3<f32>(0.62, 0.23, 0.17), vec3<f32>(0.19, 0.40, 0.62),
        vec3<f32>(0.28, 0.52, 0.34), vec3<f32>(0.76, 0.71, 0.58), vec3<f32>(0.60, 0.11, 0.05),
        vec3<f32>(0.78, 0.60, 0.28), vec3<f32>(0.66, 0.66, 0.63),
    );
    return paints[u32(pick * 7.99)];
}

fn arched(local: vec2<f32>, half_width: f32, foot: f32, spring: f32, blur: f32) -> f32 {
    let sides = half_width - abs(local.x);
    let round_top = half_width - length(vec2<f32>(local.x, max(local.y - spring, 0.0)));
    let inside = min(min(sides, round_top), local.y - foot);
    return smoothstep(-blur, blur, inside);
}

fn historic(start: Surface, wall: Wall) -> Surface {
    var surface = start;
    let base = mix(old_paint(chance(wall.seed, 90u)), wall.base, wall.has_real_color);
    surface.albedo = base;
    if wall.at.y > wall.height_m {
        return surface;
    }
    let trim = vec3<f32>(0.80, 0.78, 0.70);
    let cell = vec2<f32>(bays(wall, 1.9), wall.floor_m);
    let level = floor(wall.at.y / cell.y);
    let local = vec2<f32>(wall.at.x - (floor(wall.at.x / cell.x) + 0.5) * cell.x, wall.at.y - level * cell.y);
    let blur = max(max(wall.footprint.x, wall.footprint.y), 0.004) * 0.7;
    let far = smoothstep(0.18, 0.5, blur / cell.x * 2.0);
    let half_width = min(0.55, cell.x * 0.30);
    let is_ground = level < 0.5;
    let foot = select(0.35, 0.02, is_ground);
    let spring = cell.y * select(0.68, 0.64, is_ground);
    let surround = arched(local, half_width + 0.11, foot - 0.08, spring, blur);
    let opening = arched(local, half_width, foot, spring, blur);
    let shutters = palette(HOUSE, chance(wall.seed, 91u)) * 0.35;
    let is_door = is_ground && chance(wall.id, u32(floor(wall.at.x / cell.x) + 64.0)) > 0.4;
    let has_shutter = is_door || chance(wall.seed, 92u) > 0.65;
    let leaf = smoothstep(0.015 - blur, 0.015 + blur, abs(local.x));
    let transom = smoothstep(-blur, blur, local.y - spring);
    var pane = opening * leaf * mix(1.0, f32(!has_shutter), 1.0 - transom);
    surface.albedo = mix(surface.albedo, trim, surround - opening);
    surface.albedo = mix(surface.albedo, select(trim * 0.7, shutters, has_shutter), opening);
    let balcony = covered(wall.at.y - level * cell.y, 0.30, 1.15, wall.footprint.y)
        * covered(local.x, -half_width - 0.2, half_width + 0.2, wall.footprint.x)
        * f32(!is_ground && chance(wall.seed, 93u) > 0.45);
    let bars = repeated(wall.at.x, 0.0, 0.03, 0.13, wall.footprint.x);
    let rail = balcony * max(bars, covered(wall.at.y - level * cell.y, 1.07, 1.15, wall.footprint.y));
    surface.albedo = mix(surface.albedo, vec3<f32>(0.03, 0.035, 0.04), rail);
    pane *= 1.0 - rail;
    let cornice = repeated(wall.at.y, -0.09, 0.18, cell.y, wall.footprint.y)
        * covered(wall.at.y, cell.y - 0.2, wall.height_m - 0.3, wall.footprint.y);
    let crown = covered(wall.at.y, wall.height_m - 0.32, wall.height_m + 1.0, wall.footprint.y);
    surface.albedo = mix(surface.albedo, trim, max(cornice, crown));
    pane *= (1.0 - crown) * (1.0 - cornice);
    surface.glass = mix(pane, 0.14, far);
    surface.albedo = mix(surface.albedo, mix(base, trim * 0.55, 0.3), far);
    fill_room(&surface, wall, cell, vec2<f32>(0.0));
    return surface;
}
