struct VertexInput {
    @location(0) packed: vec4<f32>,
    @location(1) shape: vec4<f32>,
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

const WIDEST_HALF_WIDTH_M: f32 = 32.0;
const LONGEST_SIDE: f32 = 2.0;
const NARROWEST_HALF_PIXELS: f32 = 0.6;
const LIFT_M: f32 = 0.35;
const LIFT_BY_CLASS_M: f32 = 0.35;
const SURFACE_BIAS_PIXELS: f32 = 2.0;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let height = input.packed.z * input.height_reach * globals.exaggeration;
    let lift = LIFT_M + LIFT_BY_CLASS_M * input.shape.w;
    let middle = input.tile_offset
        + (input.tile_east * input.packed.x + input.tile_north * input.packed.y + up * (height + lift));
    let narrowest = NARROWEST_HALF_PIXELS * length(middle) / globals.pixels_per_radian;
    let half_width = max(input.packed.w * WIDEST_HALF_WIDTH_M, narrowest);
    let side = (normalize(input.tile_east) * input.shape.x + normalize(input.tile_north) * input.shape.y)
        * LONGEST_SIDE;
    let position = middle + side * half_width;
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.clip.z *= 1.0 + SURFACE_BIAS_PIXELS / globals.pixels_per_radian;
    output.view_position = position;
    output.up = up;
    output.surface = input.shape.z;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var tint = vec3<f32>(0.115, 0.118, 0.125);
    if input.surface > 0.75 {
        tint = vec3<f32>(0.30, 0.22, 0.13);
    } else if input.surface > 0.25 {
        tint = vec3<f32>(0.30, 0.29, 0.27);
    }
    var light = vec3<f32>(1.15);
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(input.up, globals.sun_direction);
        let day = smoothstep(-0.10, 0.10, elevation);
        let level = 0.32 + 1.05 * pow(max(elevation, 0.0), 0.6);
        let warmth = mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        light = mix(vec3<f32>(0.065, 0.085, 0.16), level * warmth, day);
    }
    return vec4<f32>(with_haze(tint * light, length(input.view_position)), 1.0);
}
