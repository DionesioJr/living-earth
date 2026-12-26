struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) ground: f32,
    @location(2) normal: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) uv: vec2<f32>,
    @location(5) tile_offset: vec3<f32>,
    @location(6) tile_east: vec3<f32>,
    @location(7) tile_north: vec3<f32>,
    @location(8) tile_up: vec3<f32>,
    @location(9) fade: vec2<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) @interpolate(flat) up: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) @interpolate(flat) albedo: vec3<f32>,
    @location(5) @interpolate(flat) material: u32,
    @location(6) @interpolate(flat) level: u32,
    @location(7) @interpolate(flat) fade: vec2<f32>,
}

const CONCRETE: u32 = 1u;
const GRAVEL: u32 = 2u;
const STRIP: u32 = 3u;
const STEEL: u32 = 4u;
const SLEEPER: u32 = 5u;
const MASONRY: u32 = 6u;
const LAMP: u32 = 7u;
const PAVING: u32 = 8u;
const GLASS: u32 = 9u;
const NEAR_ONLY: u32 = 1u;
const FAR_ONLY: u32 = 2u;
const SURFACE_BIAS_PIXELS: f32 = 1.5;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let height = input.ground * globals.exaggeration + input.position.z;
    let position = input.tile_offset
        + input.tile_east * input.position.x + input.tile_north * input.position.y + up * height;
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.clip.z *= 1.0 + SURFACE_BIAS_PIXELS / globals.pixels_per_radian;
    output.view_position = position;
    output.normal = input.tile_east * input.normal.x + input.tile_north * input.normal.y
        + up * input.normal.z;
    output.up = up;
    output.uv = input.uv;
    output.albedo = input.color.rgb * input.color.rgb;
    output.material = u32(round(input.color.a * 255.0));
    output.level = u32(round(input.normal.w * 127.0));
    output.fade = input.fade;
    return output;
}

fn speckle(cell: vec2<f32>) -> f32 {
    return fract(sin(dot(cell, vec2<f32>(12.9898, 78.233))) * 43758.547);
}

fn noise(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let share = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), at - cell);
    let low = mix(speckle(cell), speckle(cell + vec2<f32>(1.0, 0.0)), share.x);
    let high = mix(speckle(cell + vec2<f32>(0.0, 1.0)), speckle(cell + vec2<f32>(1.0, 1.0)), share.x);
    return mix(low, high, share.y);
}

fn sharp(pixel: f32, size: f32) -> f32 {
    return 1.0 - smoothstep(0.3 * size, 1.0 * size, pixel);
}

fn stones(uv: vec2<f32>, pixel: f32) -> f32 {
    let near = sharp(pixel, 0.07);
    return 1.0 + (speckle(floor(uv / 0.055)) - 0.5) * 0.9 * near
        + (noise(uv / 0.19) - 0.5) * 0.45 * sharp(pixel, 0.3) + (noise(uv / 3.5) - 0.5) * 0.25;
}

fn joints(uv: vec2<f32>, size: vec2<f32>, joint: f32, bond: f32, pixel: f32) -> f32 {
    let row = floor(uv.y / size.y);
    let shifted = vec2<f32>(uv.x + fract(row * bond) * size.x, uv.y);
    let cell = floor(shifted / size);
    let inside = shifted - cell * size;
    let edge = min(min(inside.x, size.x - inside.x), min(inside.y, size.y - inside.y));
    let line = 1.0 - smoothstep(joint - pixel, joint + pixel, edge);
    let tone = 1.0 + (speckle(cell) - 0.5) * 0.18;
    return mix(0.96, tone * (1.0 - 0.3 * line), sharp(pixel, size.y * 0.5));
}

fn covered(distance: f32, half_width: f32, pixel: f32) -> f32 {
    return clamp((half_width - distance) / pixel + 0.5, 0.0, 1.0);
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let distance = length(input.view_position);
    let pixel = max(length(fwidth(input.uv)), 0.0005);
    if input.level != 0u {
        let share = smoothstep(input.fade.x, input.fade.y, distance);
        let threshold = speckle(floor(input.clip.xy));
        if (input.level == NEAR_ONLY && threshold < share) || (input.level == FAR_ONLY && threshold >= share) {
            discard;
        }
    }
    var albedo = input.albedo;
    switch input.material {
        case CONCRETE: {
            albedo *= joints(input.uv, vec2<f32>(3.0, 1.4), 0.012, 0.0, pixel)
                * (0.9 + 0.2 * noise(input.uv / 1.3));
        }
        case GRAVEL: {
            albedo *= stones(input.uv, pixel);
        }
        case STRIP: {
            let unit = vec2<f32>(input.uv.x * 0.8, input.uv.y);
            albedo *= stones(unit, pixel);
            let across = max(fwidth(input.uv.x), 0.0001);
            let along = fwidth(input.uv.y);
            let tie = abs(fract(input.uv.y / 0.6) - 0.5) * 0.6;
            let ties = mix(0.43, covered(tie, 0.13, max(along, 0.001)), sharp(along, 0.5))
                * covered(abs(input.uv.x), 1.55, across);
            albedo = mix(albedo, vec3<f32>(0.13, 0.11, 0.09), ties * 0.7);
            let rail = covered(abs(abs(input.uv.x) - 1.05), 0.05, across);
            albedo = mix(albedo, vec3<f32>(0.20, 0.17, 0.15), rail);
        }
        case SLEEPER: {
            albedo *= 0.85 + 0.3 * noise(input.uv / 0.06) * sharp(pixel, 0.1);
        }
        case MASONRY: {
            let stain = 0.75 + 0.3 * noise(input.uv / vec2<f32>(2.5, 0.9)) + 0.15 * noise(input.uv / 0.2);
            albedo *= joints(input.uv, vec2<f32>(0.39, 0.19), 0.008, 0.5, pixel) * stain;
        }
        case PAVING: {
            albedo *= joints(input.uv, vec2<f32>(0.5, 0.5), 0.006, 0.0, pixel)
                * (0.92 + 0.16 * noise(input.uv / 1.1));
        }
        default: {}
    }
    var normal = normalize(input.normal);
    if dot(normal, input.view_position) > 0.0 {
        normal = -normal;
    }
    var light = vec3<f32>(0.55 + 0.65 * max(dot(normal, globals.relief_light), 0.0));
    var sun = vec3<f32>(0.0);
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
        sun = warmth * day;
    }
    let shade = cast_shadow(input.view_position, normal);
    light *= shade;
    var color = albedo * light;
    if input.material == STEEL || input.material == GLASS {
        let view = -input.view_position / max(distance, 0.001);
        let half_way = normalize(view + globals.sun_direction);
        let power = select(24.0, 80.0, input.material == GLASS);
        color += sun * shade * pow(max(dot(normal, half_way), 0.0), power) * 0.5;
    }
    if input.material == LAMP {
        color = mix(color, vec3<f32>(2.6, 2.3, 1.7), night);
    }
    if input.material == PAVING {
        color += albedo * vec3<f32>(0.62, 0.53, 0.36) * night;
    }
    return vec4<f32>(with_haze(color, distance), 1.0);
}
