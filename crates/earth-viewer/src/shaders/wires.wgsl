struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) ground: f32,
    @location(2) along: vec3<f32>,
    @location(3) half_width: f32,
    @location(5) tile_offset: vec3<f32>,
    @location(6) tile_east: vec3<f32>,
    @location(7) tile_north: vec3<f32>,
    @location(8) tile_up: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) @interpolate(flat) up: vec3<f32>,
    @location(2) cover: f32,
}

const NARROWEST_HALF_PIXELS: f32 = 0.6;
const FADES_FROM_M: f32 = 90.0;
const GONE_AT_M: f32 = 240.0;
const CABLE_COLOR: vec3<f32> = vec3<f32>(0.018, 0.018, 0.02);

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let height = input.ground * globals.exaggeration + input.position.z;
    let middle = input.tile_offset
        + input.tile_east * input.position.x + input.tile_north * input.position.y + up * height;
    let tangent = input.tile_east * input.along.x + input.tile_north * input.along.y + up * input.along.z;
    let side = normalize(cross(tangent, middle));
    let real = abs(input.half_width);
    let narrowest = NARROWEST_HALF_PIXELS * length(middle) / globals.pixels_per_radian;
    let drawn = max(real, narrowest);
    let position = middle + side * drawn * sign(input.half_width);
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.view_position = position;
    output.up = up;
    output.cover = real / drawn;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let distance = length(input.view_position);
    var light = 1.0;
    if globals.uses_real_sun > 0.5 {
        light = mix(0.12, 1.0, smoothstep(-0.10, 0.10, dot(input.up, globals.sun_direction)));
    }
    let alpha = input.cover * (1.0 - smoothstep(FADES_FROM_M, GONE_AT_M, distance));
    return vec4<f32>(with_haze(CABLE_COLOR * light, distance) * alpha, alpha);
}
