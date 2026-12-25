struct VertexInput {
    @location(0) packed: vec4<f32>,
    @location(2) tile_offset: vec3<f32>,
    @location(3) height_reach: f32,
    @location(4) tile_east: vec3<f32>,
    @location(5) tile_north: vec3<f32>,
    @location(6) tile_up: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) @interpolate(flat) up: vec3<f32>,
    @location(2) @interpolate(flat) surface: f32,
}

const SURFACE_CODES: f32 = 8.0;
const FIRST_PAINT: f32 = 3.5;
const SURFACE_LIFT_M: f32 = 0.30;
const PAINT_LIFT_M: f32 = 0.05;
const SURFACE_BIAS_PIXELS: f32 = 1.5;
const PAINT_BIAS_PIXELS: f32 = 0.4;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let surface = input.packed.w * SURFACE_CODES;
    let is_paint = step(FIRST_PAINT, surface);
    let height = input.packed.z * input.height_reach * globals.exaggeration;
    let lift = SURFACE_LIFT_M + PAINT_LIFT_M * is_paint;
    let position = input.tile_offset
        + (input.tile_east * input.packed.x + input.tile_north * input.packed.y + up * (height + lift));
    let bias = SURFACE_BIAS_PIXELS + PAINT_BIAS_PIXELS * is_paint;
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.clip.z *= 1.0 + bias / globals.pixels_per_radian;
    output.view_position = position;
    output.up = up;
    output.surface = surface;
    return output;
}

fn tint_of(surface: f32) -> vec3<f32> {
    if surface < 0.5 {
        return vec3<f32>(0.33, 0.25, 0.16);
    }
    if surface < 1.5 {
        return vec3<f32>(0.33, 0.33, 0.31);
    }
    if surface < 2.5 {
        return vec3<f32>(0.155, 0.158, 0.162);
    }
    if surface < 3.5 {
        return vec3<f32>(0.105, 0.108, 0.115);
    }
    if surface < 4.5 {
        return vec3<f32>(0.72, 0.50, 0.06);
    }
    return vec3<f32>(0.78, 0.78, 0.76);
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let grain = pavement_grain(input.view_position, pavement_code(input.surface));
    let tint = tint_of(input.surface) * select(1.0, grain, input.surface < 3.5);
    var light = vec3<f32>(1.15);
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(input.up, globals.sun_direction);
        let day = smoothstep(-0.10, 0.10, elevation);
        let level = 0.32 + 1.05 * pow(max(elevation, 0.0), 0.6);
        let warmth = mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        light = mix(vec3<f32>(0.065, 0.085, 0.16), level * warmth, day);
    }
    light *= cast_shadow(input.view_position, input.up);
    return vec4<f32>(with_haze(tint * light, length(input.view_position)), 1.0);
}
