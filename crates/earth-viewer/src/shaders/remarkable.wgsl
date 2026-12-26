struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) ground: f32,
    @location(2) normal: vec4<f32>,
    @location(3) color: vec4<u32>,
    @location(4) detail: vec4<f32>,
    @location(5) tile_offset: vec3<f32>,
    @location(6) tile_east: vec3<f32>,
    @location(7) tile_north: vec3<f32>,
    @location(8) tile_up: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) @interpolate(flat) up: vec3<f32>,
    @location(3) detail: vec4<f32>,
    @location(4) @interpolate(flat) albedo: vec3<f32>,
    @location(5) @interpolate(flat) material: u32,
    @location(6) surface: vec3<f32>,
}

const MATTE: u32 = 0u;
const ROOM: u32 = 1u;
const GLASS: u32 = 2u;
const WATER: u32 = 3u;
const PLANTS: u32 = 4u;
const PLANKS: u32 = 5u;
const SOFFIT: u32 = 6u;
const SIGN: u32 = 7u;
const FLOATS: u32 = 128u;
const LAMP: vec3<f32> = vec3<f32>(1.0, 0.62, 0.30);
const LIT_SHARE: f32 = 0.55;

fn linear_from_srgb(encoded: vec3<f32>) -> vec3<f32> {
    let low = encoded / 12.92;
    let high = pow((encoded + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, encoded <= vec3<f32>(0.04045));
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    var height = input.ground * globals.exaggeration + input.position.z;
    if (input.color.a & FLOATS) != 0u {
        height = input.position.z + globals.sea_level;
    }
    let position = input.tile_offset
        + input.tile_east * input.position.x + input.tile_north * input.position.y + up * height;
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.view_position = position;
    output.normal = input.tile_east * input.normal.x + input.tile_north * input.normal.y + up * input.normal.z;
    output.up = up;
    output.detail = input.detail;
    output.albedo = linear_from_srgb(vec3<f32>(input.color.rgb) / 255.0);
    output.material = input.color.a & (FLOATS - 1u);
    output.surface = vec3<f32>(input.position.xy, input.position.z);
    return output;
}

struct Lighting {
    color: vec3<f32>,
    day: f32,
    night: f32,
}

fn lighting(input: VertexOutput, normal: vec3<f32>) -> Lighting {
    var light = vec3<f32>(0.55 + 0.65 * max(dot(normal, globals.relief_light), 0.0));
    var day = 1.0;
    var night = 0.0;
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(input.up, globals.sun_direction);
        day = smoothstep(-0.10, 0.10, elevation);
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
    return Lighting(light, day, night);
}

fn facing_eye(input: VertexOutput) -> vec3<f32> {
    let normal = normalize(input.normal);
    return select(normal, -normal, dot(normal, input.view_position) > 0.0);
}

fn mirrored_sky(direction: vec3<f32>, up: vec3<f32>, daylight: f32) -> vec3<f32> {
    let height = dot(direction, up);
    let sky = mix(globals.haze_color, vec3<f32>(0.14, 0.31, 0.62), smoothstep(0.0, 0.55, height));
    let below = vec3<f32>(0.09, 0.11, 0.12);
    let seen = mix(below, sky, smoothstep(-0.02, 0.10, height));
    return seen * mix(0.04, 1.0, daylight);
}

fn chance(seed: f32, salt: f32) -> f32 {
    return fract(sin(seed * 91.7 + salt * 17.3) * 43758.547);
}

fn room_light(seed: f32) -> f32 {
    return step(chance(seed, 1.0), LIT_SHARE) * (0.55 + 0.45 * chance(seed, 2.0));
}
