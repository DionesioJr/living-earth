struct VertexInput {
    @location(0) packed: vec4<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) tile_offset: vec3<f32>,
    @location(3) height_reach: f32,
    @location(4) tile_east: vec3<f32>,
    @location(5) tile_north: vec3<f32>,
    @location(6) tile_up: vec3<f32>,
    @location(7) color: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) @interpolate(flat) up: vec3<f32>,
    @location(3) above_ground: f32,
    @location(4) @interpolate(flat) has_known_height: f32,
    @location(5) @interpolate(flat) color: vec4<f32>,
}

const FLOOR_HEIGHT_M: f32 = 3.0;

fn linear_from_srgb(encoded: vec3<f32>) -> vec3<f32> {
    let low = encoded / 12.92;
    let high = pow((encoded + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, encoded <= vec3<f32>(0.04045));
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let lift = input.packed.z * input.height_reach * globals.exaggeration;
    let position = input.tile_offset
        + (input.tile_east * input.packed.x + input.tile_north * input.packed.y + up * lift);
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.view_position = position;
    output.normal = normalize(input.tile_east) * input.normal.x
        + normalize(input.tile_north) * input.normal.y
        + up * input.normal.z;
    output.up = up;
    output.above_ground = input.packed.w * input.height_reach;
    output.has_known_height = input.normal.w;
    output.color = vec4<f32>(linear_from_srgb(input.color.rgb), input.color.a);
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let normal = normalize(input.normal);
    let distance = length(input.view_position);
    let is_wall = 1.0 - clamp(dot(normal, input.up), 0.0, 1.0);
    var tint = mix(vec3<f32>(0.50, 0.42, 0.35), vec3<f32>(0.62, 0.59, 0.54), is_wall);
    if input.has_known_height < 0.5 {
        tint = vec3<f32>(0.27, 0.30, 0.34);
    }
    tint = mix(tint, input.color.rgb, input.color.a);
    let storey = input.above_ground / FLOOR_HEIGHT_M;
    let blur = max(fwidth(storey), 0.0001);
    let band = smoothstep(0.30, 0.30 + blur, fract(storey))
        * (1.0 - smoothstep(0.75 - blur, 0.75, fract(storey)));
    let visibility = is_wall * input.has_known_height * (1.0 - smoothstep(0.15, 0.45, blur));
    tint *= 1.0 - 0.35 * band * visibility;

    var light = vec3<f32>(0.55 + 0.65 * max(dot(normal, globals.relief_light), 0.0));
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(input.up, globals.sun_direction);
        let day = smoothstep(-0.10, 0.10, elevation);
        let warmth = mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        let direct = max(dot(normal, globals.sun_direction), 0.0) * smoothstep(-0.02, 0.05, elevation);
        let sky_view = 0.75 + 0.25 * dot(normal, input.up);
        let sunlit = warmth * (0.45 * sky_view + 0.85 * direct);
        light = mix(vec3<f32>(0.065, 0.085, 0.16) * sky_view, sunlit, day);
    }
    return vec4<f32>(with_haze(tint * light, distance), 1.0);
}
