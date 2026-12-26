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
    night: f32,
}

fn lighting(input: VertexOutput, normal: vec3<f32>) -> Lighting {
    let visible = sun_visibility(input.view_position, normal);
    return Lighting(surface_light(normal, input.up, visible), lamps_on(input.up));
}

fn facing_eye(input: VertexOutput) -> vec3<f32> {
    let normal = normalize(input.normal);
    return select(normal, -normal, dot(normal, input.view_position) > 0.0);
}

fn mirrored_sky(direction: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
    let height = dot(direction, up);
    var sky = mix(globals.haze_color, sky_light(up, up) * PER_PI, smoothstep(0.0, 0.55, height));
    if globals.physical_sky > 0.5 {
        sky = sky_radiance(normalize(direction - up * min(height - 0.01, 0.0)));
    }
    let below = vec3<f32>(0.09, 0.11, 0.12) * surface_light(up, up, 1.0);
    return mix(below, sky, smoothstep(-0.02, 0.10, height));
}

fn chance(seed: f32, salt: f32) -> f32 {
    return fract(sin(seed * 91.7 + salt * 17.3) * 43758.547);
}

fn room_light(seed: f32) -> f32 {
    return step(chance(seed, 1.0), LIT_SHARE) * (0.55 + 0.45 * chance(seed, 2.0));
}
