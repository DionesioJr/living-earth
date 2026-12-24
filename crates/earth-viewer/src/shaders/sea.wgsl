struct VertexInput {
    @builtin(vertex_index) index: u32,
    @location(0) position: vec3<f32>,
    @location(1) height: f32,
    @location(3) tile_offset: vec3<f32>,
    @location(4) skirt: f32,
    @location(5) tile_center: vec3<f32>,
    @location(6) has_relief: f32,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) depth: f32,
    @location(1) up: vec3<f32>,
    @location(2) view_position: vec3<f32>,
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = surface_up(input.tile_center, input.position);
    let position = input.tile_offset + (input.position + up * globals.sea_level);
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.depth = globals.sea_level - input.height * globals.exaggeration;
    output.up = up;
    output.view_position = position;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let distance = length(input.view_position);
    let facing = abs(dot(normalize(input.up), input.view_position / distance));
    let reflection = min(0.03 + 0.97 * pow(1.0 - facing, 5.0), 0.35);
    let thickness = 1.0 - exp(-max(input.depth, 0.0) / 35.0);
    let shallow = vec3<f32>(0.06, 0.34, 0.38);
    let deep = vec3<f32>(0.012, 0.085, 0.17);
    let brightness = mix(0.03, 1.0, globals.daylight);
    let water = mix(shallow, deep, thickness) * brightness;
    let color = with_haze(mix(water, globals.haze_color, reflection), distance);
    let alpha = max(mix(0.45, 0.97, thickness), reflection) * globals.sea;
    return vec4<f32>(color * alpha, alpha);
}
