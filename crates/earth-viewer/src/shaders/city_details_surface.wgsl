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

fn pattern(material: u32, uv: vec2<f32>) -> f32 {
    let broad = 1.0 + (speckle(floor(uv / 7.0)) - 0.5) * 0.04;
    switch material {
        case CONCRETE: {
            return broad * jointed(uv, vec2<f32>(2.4, 2.4), 0.012, 0.0, 0.10);
        }
        case SLABS: {
            return broad * jointed(uv, vec2<f32>(0.9, 0.45), 0.010, 0.5, 0.20);
        }
        case COBBLES: {
            return broad * jointed(uv, vec2<f32>(0.24, 0.16), 0.022, 0.5, 0.55);
        }
        case PAVERS: {
            return broad * jointed(uv, vec2<f32>(0.42, 0.22), 0.015, 0.5, 0.32);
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
        case MOSAIC: {
            return broad * mosaic(uv);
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
    var light = vec3<f32>(0.55 + 0.65 * max(dot(normal, globals.relief_light), 0.0));
    var night = 0.0;
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(input.up, globals.sun_direction);
        let day = smoothstep(-0.10, 0.10, elevation);
        night = 1.0 - smoothstep(-0.04, 0.12, elevation);
        let warmth = mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        let facing = dot(normal, input.up);
        let direct = max(dot(normal, globals.sun_direction), 0.0) * smoothstep(-0.02, 0.05, elevation);
        let level = mix(
            0.45 * (0.75 + 0.25 * facing) + 0.85 * direct,
            0.32 + 1.05 * pow(max(elevation, 0.0), 0.6),
            smoothstep(0.8, 1.0, facing),
        );
        light = mix(vec3<f32>(0.065, 0.085, 0.16), level * warmth, day);
    }
    light *= cast_shadow(input.view_position, normal);
    var color = input.albedo * surface * light;
    if input.material == RIPPLES {
        let glance = 1.0 - abs(dot(normal, normalize(input.view_position)));
        let wave = noise(input.uv / 0.45) * noise(input.uv / 1.7 + vec2<f32>(7.0, 3.0));
        let reflected = vec3<f32>(0.22, 0.34, 0.50) * light;
        color = mix(color, reflected, clamp(glance * glance * (0.55 + 0.6 * wave), 0.0, 0.8));
    }
    if input.material == LAMP_GLASS {
        color = mix(color, input.albedo * 3.2, night);
    }
    return vec4<f32>(with_haze(color, distance), 1.0);
}
