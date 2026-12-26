struct FacadeStyle {
    wall: vec4<f32>,
    trim: vec4<f32>,
    frame: vec4<f32>,
    plinth: vec4<f32>,
    rail: vec4<f32>,
    shape: vec4<f32>,
    floors: array<vec4<f32>, 20>,
}

@group(1) @binding(3) var<uniform> facade_styles: array<FacadeStyle, 128>;

const PILASTERS: u32 = 1u;
const RUSTICATION: u32 = 2u;
const BALUSTRADE: u32 = 4u;
const VARIES_PAINT: u32 = 8u;
const CORNICES: u32 = 16u;

const RECT: u32 = 1u;
const ARCH: u32 = 2u;
const SEGMENT: u32 = 3u;
const RIBBON: u32 = 4u;

const SHUTTER: u32 = 1u;
const DOOR: u32 = 2u;
const GRILLE: u32 = 3u;
const VOID: u32 = 4u;

struct Opening {
    kind: u32,
    half_width: f32,
    sill: f32,
    top: f32,
}

fn old_paint(pick: f32) -> vec3<f32> {
    var paints = array<vec3<f32>, 8>(
        vec3<f32>(0.72, 0.45, 0.09), vec3<f32>(0.62, 0.23, 0.17), vec3<f32>(0.33, 0.52, 0.70),
        vec3<f32>(0.42, 0.62, 0.45), vec3<f32>(0.76, 0.71, 0.58), vec3<f32>(0.60, 0.20, 0.10),
        vec3<f32>(0.78, 0.60, 0.28), vec3<f32>(0.70, 0.69, 0.65),
    );
    return paints[u32(pick * 7.99)];
}

fn spring_height(opening: Opening) -> f32 {
    if opening.kind == ARCH {
        return opening.top - opening.half_width;
    }
    if opening.kind == SEGMENT {
        return opening.top - opening.half_width * 0.3;
    }
    return mix(opening.sill, opening.top, 0.74);
}

fn inside(point: vec2<f32>, opening: Opening) -> f32 {
    let sides = opening.half_width - abs(point.x);
    var depth = min(min(sides, point.y - opening.sill), opening.top - point.y);
    if opening.kind == ARCH {
        let round_top = opening.half_width - length(vec2<f32>(point.x, max(point.y - spring_height(opening), 0.0)));
        depth = min(min(sides, round_top), point.y - opening.sill);
    } else if opening.kind == SEGMENT {
        let rise = opening.half_width * 0.3;
        let radius = (opening.half_width * opening.half_width + rise * rise) / (2.0 * rise);
        let bend = radius - length(vec2<f32>(point.x, point.y - (opening.top - radius)));
        depth = min(min(sides, bend), point.y - opening.sill);
    }
    return depth;
}

fn balusters(x: f32, footprint: f32) -> f32 {
    return repeated(x, 0.0, 0.15, 0.34, footprint);
}

fn described(start: Surface, wall: Wall) -> Surface {
    var surface = start;
    let flags = u32(facade_styles[wall.style].shape.w);
    var base = facade_styles[wall.style].wall.rgb;
    if (flags & VARIES_PAINT) != 0u {
        base = mix(old_paint(chance(wall.seed, 90u)), wall.base, wall.has_real_color);
    }
    let trim = facade_styles[wall.style].trim.rgb;
    let frame = facade_styles[wall.style].frame.rgb;
    let plinth = facade_styles[wall.style].plinth.rgb;
    let rail = facade_styles[wall.style].rail.rgb;
    let shape = facade_styles[wall.style].shape;
    surface.albedo = base;
    let x = wall.at.x;
    let y = wall.at.y;
    if y > wall.height_m {
        return surface;
    }
    let footprint = wall.footprint;
    let blur = max(max(footprint.x, footprint.y), 0.004) * 0.7;
    let stretch = max(wall.height_m - shape.y, 1.0) / max(facade_styles[wall.style].trim.w, 1.0);
    let floor_count = u32(facade_styles[wall.style].wall.w);
    var level = 0u;
    for (var index = 1u; index < floor_count; index += 1u) {
        if y >= facade_styles[wall.style].floors[index * 2u].x * stretch {
            level = index;
        }
    }
    let first = facade_styles[wall.style].floors[level * 2u];
    let second = facade_styles[wall.style].floors[level * 2u + 1u];
    let storey_bottom = first.x * stretch;
    let storey = first.y * stretch;
    let local_y = y - storey_bottom;
    let count = max(floor(wall.length_m / shape.x + 0.5), 1.0);
    let cell = wall.length_m / count;
    let column = floor(x / cell);
    var local_x = x - (column + 0.5) * cell;

    let parapet_base = wall.height_m - shape.y;
    if shape.y > 0.0 && y > parapet_base {
        if (flags & BALUSTRADE) != 0u {
            let gap = covered(y, parapet_base + 0.28, wall.height_m - 0.22, footprint.y)
                * (1.0 - balusters(x, footprint.x))
                * covered(local_x, -cell * 0.5 + 0.25, cell * 0.5 - 0.25, footprint.x);
            surface.albedo = mix(mix(base, trim, 0.7), base * 0.22, gap);
        }
        let coping = covered(y, wall.height_m - 0.2, wall.height_m + 1.0, footprint.y);
        surface.albedo = mix(surface.albedo, trim, coping);
        return surface;
    }

    let code = u32(second.y);
    var opening = Opening(code % 10u, min(first.z * 0.5, cell * 0.44), first.w * stretch, min(second.x * stretch, storey - 0.18));
    let fill = code / 10u;
    let dressing = u32(second.z);
    let balcony = dressing % 10u;
    let crown_kind = dressing / 10u;
    var is_centre = false;
    if second.w > 0.0 && wall.length_m > second.w + 0.6 {
        let cell_centre = (column + 0.5) * cell;
        if abs(cell_centre - wall.length_m * 0.5) < (second.w + cell) * 0.5 - 0.05 {
            local_x = x - wall.length_m * 0.5;
            opening.half_width = second.w * 0.5;
            is_centre = true;
        }
    }
    if opening.kind == RIBBON {
        opening.half_width = cell * 0.5 - 0.02;
    }
    let has_opening = opening.kind != 0u && wall.length_m > opening.half_width * 2.0 + 0.2;
    let point = vec2<f32>(local_x, local_y);
    let shift = wall.ray.xy / max(wall.ray.z, 0.3) * 0.16;
    var hole = 0.0;
    var surround = 0.0;
    var deep = 0.0;
    if has_opening {
        let depth = inside(point, opening);
        hole = smoothstep(-blur, blur, depth);
        surround = smoothstep(-blur, blur, depth + select(0.15, 0.05, opening.kind == RIBBON));
        deep = hole * smoothstep(-blur, blur, inside(point + shift, opening));
    }

    if (flags & RUSTICATION) != 0u && level == 0u {
        surface.albedo *= 1.0 - 0.28 * repeated(y, 0.0, 0.05, 0.45, footprint.y);
    }
    if (flags & PILASTERS) != 0u && !is_centre && cell * 0.5 - opening.half_width > 0.3 {
        let pier = covered(cell * 0.5 - abs(local_x), -1.0, 0.17, footprint.x);
        surface.albedo = mix(surface.albedo, mix(base, trim, 0.75), pier);
    }
    surface.albedo = mix(surface.albedo, trim, surround - hole);

    let spring = spring_height(opening);
    let fanlight = smoothstep(-blur, blur, local_y - spring);
    let mullion = covered(local_x, -0.03, 0.03, footprint.x);
    let transom = covered(local_y, spring - 0.05, spring + 0.05, footprint.y);
    let glazing = max(
        repeated(local_x + 0.015, 0.0, 0.035, max(opening.half_width * 0.5, 0.2), footprint.x),
        repeated(local_y - opening.sill, 0.0, 0.035, 0.55, footprint.y),
    );
    var leaf = frame;
    var bars = max(max(mullion, transom), glazing * 0.8);
    var pane = 1.0;
    if fill == SHUTTER {
        let slats = repeated(local_y, 0.0, 0.035, 0.12, footprint.y);
        leaf = frame * (1.0 - 0.3 * slats) * (1.0 - 0.45 * mullion);
        pane = fanlight;
    } else if fill == DOOR {
        let panel = window(vec2<f32>(abs(local_x), local_y - opening.sill), vec2<f32>(0.12, 0.25), vec2<f32>(max(opening.half_width - 0.14, 0.2), 0.95), vec2<f32>(20.0, 1.2), footprint);
        leaf = frame * (1.0 - 0.3 * panel) * (1.0 - 0.5 * mullion);
        pane = fanlight;
    } else if fill == GRILLE {
        bars = max(repeated(local_x, 0.0, 0.045, 0.24, footprint.x), repeated(local_y, 0.0, 0.045, 0.5, footprint.y));
        leaf = trim * 0.85;
    } else if fill == VOID {
        leaf = vec3<f32>(0.025, 0.022, 0.02);
        bars = 1.0;
    }
    let solid = select(bars, max(bars, 1.0 - pane), fill == SHUTTER || fill == DOOR);
    surface.albedo = mix(surface.albedo, leaf, hole);
    surface.albedo = mix(surface.albedo, surface.albedo * 0.4, hole - deep);
    var glass = deep * (1.0 - solid);

    let is_ribbon = opening.kind == RIBBON;
    if has_opening && !is_ribbon {
        let reach = opening.half_width + 0.14;
        let sill_line = covered(local_y, opening.sill - 0.13, opening.sill, footprint.y)
            * covered(local_x, -reach, reach, footprint.x) * f32(opening.sill > 0.3);
        surface.albedo = mix(surface.albedo, trim, sill_line);
        if crown_kind > 0u {
            let share = clamp(local_x / (reach + 0.1), -1.0, 1.0);
            let rise = select(1.0 - abs(share), sqrt(1.0 - share * share), crown_kind == 2u) * 0.34;
            let low = opening.top + 0.2;
            let hood = covered(local_y, low, low + 0.09 + rise, footprint.y)
                * covered(local_x, -reach - 0.1, reach + 0.1, footprint.x);
            surface.albedo = mix(surface.albedo, trim, hood);
            glass *= 1.0 - hood;
        }
    }
    if balcony > 0u {
        let along = select(covered(local_x, -opening.half_width - 0.25, opening.half_width + 0.25, footprint.x), 1.0, balcony == 2u);
        let stone = (flags & BALUSTRADE) != 0u;
        let posts = select(repeated(x, 0.0, 0.03, 0.15, footprint.x), balusters(x, footprint.x), stone);
        let posted = max(posts * covered(local_y, 0.0, 1.0, footprint.y), covered(local_y, 0.9, 1.0, footprint.y)) * along;
        surface.albedo = mix(surface.albedo, select(rail, trim, stone), posted);
        glass *= 1.0 - posted;
    }
    if (flags & CORNICES) != 0u {
        let band = select(0.0, covered(y, storey_bottom - 0.16, storey_bottom + 0.1, footprint.y), level > 0u);
        let crown = covered(y, parapet_base - 0.4, parapet_base, footprint.y);
        surface.albedo = mix(surface.albedo, trim, max(band, crown));
        glass *= 1.0 - max(band, crown);
    }
    let footing = covered(y, -5.0, shape.z, footprint.y) * (1.0 - hole);
    surface.albedo = mix(surface.albedo, plinth, footing);

    let far = smoothstep(0.18, 0.5, blur / cell * 2.0);
    if far > 0.0 {
        let share = clamp(opening.half_width * 2.0 / cell, 0.0, 1.0)
            * clamp((opening.top - opening.sill) / max(storey, 0.1), 0.0, 1.0) * f32(has_opening);
        let glazed = select(1.0, 0.25, fill == SHUTTER || fill == DOOR) * select(1.0, 0.0, fill == VOID);
        let average = mix(mix(base, trim, 0.18), leaf * 0.8, share * (1.0 - glazed * 0.6));
        surface.albedo = mix(surface.albedo, average, far);
        glass = mix(glass, share * glazed * 0.6, far);
    }
    surface.glass = glass;
    if fill == VOID {
        surface.glass = 0.0;
    }
    fill_room(&surface, wall, vec2<f32>(cell, storey), vec2<f32>(0.0, storey_bottom - f32(level) * storey));
    return surface;
}
