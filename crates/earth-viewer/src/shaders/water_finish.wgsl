struct Reflection {
    near: f32,
    width: f32,
    height: f32,
    fade: f32,
}

struct Shore {
    east: vec4<f32>,
    north: vec4<f32>,
    origin: vec4<f32>,
}

@group(1) @binding(0) var scene_color: texture_2d<f32>;
@group(1) @binding(1) var scene_depth: texture_depth_multisampled_2d;
@group(1) @binding(2) var<uniform> reflection: Reflection;
@group(1) @binding(3) var<uniform> shore: Shore;

const HIGH_WATER_M: f32 = 1.1;
const SOAKED_ABOVE_M: f32 = 0.35;
const WALL_SEEN_WITHIN_M: f32 = 900.0;

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

fn position_of(pixel: vec2<i32>) -> vec4<f32> {
    let depth = textureLoad(scene_depth, pixel, 0);
    if depth <= 0.0 {
        return vec4<f32>(0.0);
    }
    let ndc = (vec2<f32>(pixel) + 0.5) / vec2<f32>(reflection.width, reflection.height) * vec2<f32>(2.0, -2.0)
        + vec2<f32>(-1.0, 1.0);
    let ray = globals.camera_forward.xyz
        + globals.camera_right.xyz * ndc.x * globals.tan_half_width
        + globals.camera_up.xyz * ndc.y * globals.tan_half_height;
    return vec4<f32>(ray * reflection.near / depth, 1.0);
}

fn uprightness(pixel: vec2<i32>, center: vec3<f32>) -> f32 {
    let limit = vec2<i32>(i32(reflection.width) - 1, i32(reflection.height) - 1);
    let left = position_of(max(pixel - vec2<i32>(1, 0), vec2<i32>(0))).xyz - center;
    let right = position_of(min(pixel + vec2<i32>(1, 0), limit)).xyz - center;
    let above = position_of(max(pixel - vec2<i32>(0, 1), vec2<i32>(0))).xyz - center;
    let below = position_of(min(pixel + vec2<i32>(0, 1), limit)).xyz - center;
    let across = select(right, -left, dot(left, left) < dot(right, right));
    let down = select(below, -above, dot(above, above) < dot(below, below));
    let normal = cross(down, across);
    return 1.0 - abs(dot(normalize(normal), globals.local_up.xyz));
}

fn speckle(place: vec2<f32>) -> f32 {
    let cell = floor(place);
    var value = fract(vec3<f32>(cell.xyx) * 0.1031);
    value += dot(value, value.yzx + 33.33);
    return fract((value.x + value.y) * value.z);
}

@fragment
fn fragment_main(@builtin(position) clip: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(clip.xy);
    var color = textureLoad(scene_color, pixel, 0).rgb;
    let found = position_of(pixel);
    let position = found.xyz;
    let ahead = dot(position, globals.camera_forward.xyz);
    if found.w <= 0.0 || ahead > WALL_SEEN_WITHIN_M || globals.sea < 0.99 {
        return vec4<f32>(color, 1.0);
    }
    let along = vec2<f32>(dot(position, shore.east.xyz), dot(position, shore.north.xyz));
    let height = shore.east.w + dot(position, globals.local_up.xyz) + dot(along, along) / 12742000.0;
    let above_mean = height + globals.sea_level;
    if height < -0.15 || above_mean > HIGH_WATER_M + 0.15 {
        return vec4<f32>(color, 1.0);
    }
    let wall = smoothstep(0.55, 0.85, uprightness(pixel, position));
    if wall <= 0.0 {
        return vec4<f32>(color, 1.0);
    }
    let place = along + shore.origin.xy;
    let time = shore.origin.z;
    let ragged = (speckle(place * 2.3) - 0.5) * 0.12 + (speckle(place * 0.4) - 0.5) * 0.14;
    let tidal = 1.0 - smoothstep(HIGH_WATER_M - 0.08, HIGH_WATER_M + 0.04, above_mean + ragged);
    color = mix(color, color * vec3<f32>(0.62, 0.66, 0.46), tidal * wall);
    let dirt_line = 1.0 - smoothstep(0.03, 0.09, abs(above_mean + ragged - HIGH_WATER_M + 0.08));
    color = mix(color, color * vec3<f32>(0.45, 0.4, 0.3), dirt_line * wall);
    let soaked = 1.0 - smoothstep(SOAKED_ABOVE_M - 0.12, SOAKED_ABOVE_M, height + ragged);
    color = mix(color, color * 0.5, soaked * wall);
    let lapping = 0.05 + 0.04 * sin(time * 1.4 + along.x * 1.7 + along.y * 1.1);
    let foam = (1.0 - smoothstep(lapping, lapping + 0.05, height))
        * smoothstep(0.25, 0.7, speckle(place * 5.0 + time * 0.7));
    let up = globals.local_up.xyz;
    color = mix(color, tone(vec3<f32>(0.5, 0.52, 0.48) * surface_light(up, up, 1.0)), foam * wall * 0.8);
    return vec4<f32>(color, 1.0);
}
