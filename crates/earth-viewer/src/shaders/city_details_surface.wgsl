fn speckle(cell: vec2<f32>) -> f32 {
    return fract(sin(dot(cell, vec2<f32>(12.9898, 78.233))) * 43758.547);
}

fn jointed(uv: vec2<f32>, size: vec2<f32>, joint: f32, bond: f32, variation: f32) -> f32 {
    let row = floor(uv.y / size.y);
    let shifted = vec2<f32>(uv.x + fract(row * bond) * size.x, uv.y);
    let cell = floor(shifted / size);
    let inside = (shifted - cell * size);
    let edge = min(min(inside.x, size.x - inside.x), min(inside.y, size.y - inside.y));
    let pixel = max(length(fwidth(uv)), 0.0005);
    let line = 1.0 - smoothstep(joint - pixel, joint + pixel, edge);
    let detail = 1.0 - smoothstep(0.25, 0.8, pixel / size.y);
    let tone = 1.0 + (speckle(cell) - 0.5) * variation;
    return mix(1.0 - 2.0 * joint / size.y * 0.4, tone * (1.0 - 0.4 * line), detail);
}

fn noise(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let share = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), at - cell);
    let low = mix(speckle(cell), speckle(cell + vec2<f32>(1.0, 0.0)), share.x);
    let high = mix(speckle(cell + vec2<f32>(0.0, 1.0)), speckle(cell + vec2<f32>(1.0, 1.0)), share.x);
    return mix(low, high, share.y);
}

fn grained(uv: vec2<f32>, size: f32, fine: f32, broad: f32) -> f32 {
    let pixel = max(length(fwidth(uv)), 0.0005);
    let detail = 1.0 - smoothstep(0.3, 1.0, pixel / size);
    return 1.0 + (speckle(floor(uv / size)) - 0.5) * fine * detail + (noise(uv / 3.0) - 0.5) * broad;
}

fn mosaic(uv: vec2<f32>) -> f32 {
    let pixel = max(length(fwidth(uv)), 0.0005);
    let stone = floor(uv / 0.07 + vec2<f32>(noise(uv / 0.11), noise(uv / 0.13)));
    let near = 1.0 - smoothstep(0.015, 0.06, pixel);
    return 1.0 + (speckle(stone) - 0.5) * 0.45 * near + (noise(uv / 1.9) - 0.5) * 0.12;
}

fn portuguese_stone(uv: vec2<f32>) -> f32 {
    let size = 1.4;
    let cell = floor(uv / size);
    var local = uv / size - cell;
    if speckle(cell) > 0.5 {
        local.x = 1.0 - local.x;
    }
    let swirl = min(
        abs(length(local) - 0.5),
        abs(length(local - vec2<f32>(1.0)) - 0.5),
    ) * size;
    let pixel = max(length(fwidth(uv)), 0.0005);
    let drawing = 1.0 - smoothstep(0.13 - pixel, 0.13 + pixel, swirl);
    let coverage = mix(drawing, 0.29, smoothstep(0.25, 0.9, pixel));
    return mosaic(uv) * mix(1.0, 0.12, coverage);
}

fn worn(uv: vec2<f32>) -> f32 {
    let pixel = max(length(fwidth(uv)), 0.0005);
    let fine = 1.0 - smoothstep(0.008, 0.04, pixel);
    let chips = (speckle(floor(uv / 0.012)) - 0.5) * 0.14 * fine;
    let patches = (noise(uv / 0.35) - 0.5) * 0.12 + (noise(uv / 1.9) - 0.5) * 0.16;
    let stains = smoothstep(0.62, 0.95, noise(uv / 0.9 + vec2<f32>(17.0, 5.0))) * 0.10;
    return 1.0 + chips + patches - stains;
}

fn arc_distance(at: vec2<f32>, centre: vec2<f32>, radius: f32, begin: f32, sweep: f32) -> f32 {
    let offset = at - centre;
    let turn = fract((atan2(offset.y, offset.x) - begin) / 6.2831853) * 6.2831853;
    if turn <= sweep {
        return abs(length(offset) - radius);
    }
    let first = centre + radius * vec2<f32>(cos(begin), sin(begin));
    let last = centre + radius * vec2<f32>(cos(begin + sweep), sin(begin + sweep));
    return min(distance(at, first), distance(at, last));
}

fn scroll_distance(at: vec2<f32>) -> f32 {
    var found = arc_distance(at, vec2<f32>(0.0, 0.34), 0.34, -1.5707963, 4.4);
    found = min(found, arc_distance(at, vec2<f32>(-0.07, 0.36), 0.17, 2.83, 4.2));
    found = min(found, arc_distance(at, vec2<f32>(0.0, -0.34), 0.34, 1.5707963, 4.4));
    return min(found, arc_distance(at, vec2<f32>(0.07, -0.36), 0.17, -0.31, 4.2));
}

fn scrolled_stone(uv: vec2<f32>) -> f32 {
    let size = vec2<f32>(2.1, 1.7);
    let cell = floor(uv / size);
    var local = uv - (cell + 0.5) * size;
    if fract((cell.x + cell.y) * 0.5) > 0.25 {
        local.x = -local.x;
    }
    var line = scroll_distance(local);
    let corner = abs(local) - size * 0.5;
    line = min(line, abs(length(corner - vec2<f32>(0.14, 0.0)) - 0.27));
    line = min(line, abs(length(corner + vec2<f32>(0.14, 0.0)) - 0.27));
    let pixel = max(length(fwidth(uv)), 0.0005);
    let drawing = 1.0 - smoothstep(0.045 - pixel, 0.045 + pixel, line);
    let coverage = mix(drawing, 0.17, smoothstep(0.12, 0.5, pixel));
    return mosaic(uv) * mix(1.0, 0.10, coverage);
}

fn pattern(material: u32, uv: vec2<f32>) -> f32 {
    let broad = 1.0 + (speckle(floor(uv / 7.0)) - 0.5) * 0.04;
    switch material {
        case CONCRETE: {
            return broad * jointed(uv, vec2<f32>(1.5, 1.5), 0.008, 0.0, 0.10);
        }
        case SLABS: {
            return broad * jointed(uv, vec2<f32>(0.40, 0.20), 0.004, 0.5, 0.20);
        }
        case COBBLES: {
            return broad * jointed(uv, vec2<f32>(0.18, 0.12), 0.010, 0.5, 0.55);
        }
        case PAVERS: {
            return broad * jointed(uv, vec2<f32>(0.20, 0.10), 0.004, 0.5, 0.32);
        }
        case MASONRY: {
            return jointed(uv, vec2<f32>(0.85, 0.42), 0.022, 0.5, 0.40);
        }
        case GRAIN: {
            return grained(uv, 0.06, 0.45, 0.22);
        }
        case GRASS: {
            let near = 1.0 - smoothstep(0.02, 0.12, length(fwidth(uv)));
            return 1.0 + (noise(uv / 0.11) - 0.5) * 0.7 * near + (noise(uv / 1.3) - 0.5) * 0.3
                + (noise(uv / 6.0) - 0.5) * 0.3;
        }
        case PORTUGUESE_STONE: {
            return broad * portuguese_stone(uv);
        }
        case SCROLLS: {
            return broad * scrolled_stone(uv);
        }
        case MOSAIC: {
            return broad * mosaic(uv);
        }
        case TILED: {
            return worn(uv) * jointed(uv, vec2<f32>(0.27, 0.27), 0.006, 0.0, 0.14);
        }
        case WORN: {
            return worn(uv);
        }
        case BRONZE: {
            return 1.0 + (noise(uv / 0.09) - 0.5) * 0.45 + (noise(uv / 0.014) - 0.5) * 0.2;
        }
        case WALL_PANEL: {
            return wall_panels(uv);
        }
        case PLANKS: {
            return jointed(uv, vec2<f32>(2.2, 0.16), 0.008, 0.4, 0.35);
        }
        default: {
            return 1.0;
        }
    }
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let distance = length(input.view_position);
    var normal = normalize(input.normal);
    if dot(normal, input.view_position) > 0.0 {
        normal = -normal;
    }
    let surface = pattern(input.material, input.uv);
    let night = lamps_on(input.up);
    let visible = sun_visibility(input.view_position, normal);
    let light = surface_light(normal, input.up, visible);
    if SHOWS_GRIME {
        if input.material == GRIME && !grime_shows(input.uv) {
            discard;
        }
    }
    var color = paving(input.material, input.uv, input.albedo, surface) * light;
    if input.material == REFLECT_GLASS || input.material == SHOP_GLASS {
        color = glazed(input, normal, night);
    }
    if input.material == RIPPLES {
        let glance = 1.0 - abs(dot(normal, normalize(input.view_position)));
        let wave = noise(input.uv / 0.45) * noise(input.uv / 1.7 + vec2<f32>(7.0, 3.0));
        let reflected = sky_light(input.up, input.up) * PER_PI;
        color = mix(color, reflected, clamp(glance * glance * (0.55 + 0.6 * wave), 0.0, 0.8));
    }
    if input.material == BRONZE && globals.uses_real_sun > 0.5 {
        let halfway = normalize(globals.sun_direction - normalize(input.view_position));
        let glint = pow(max(dot(normal, halfway), 0.0), 24.0);
        color += input.albedo * sun_beam(input.up) * glint * visible * 1.2;
    }
    if input.material == LAMP_GLASS {
        color = mix(color, glow(input.albedo * 3.2), night);
    }
    return vec4<f32>(finish(color, input.view_position), 1.0);
}
