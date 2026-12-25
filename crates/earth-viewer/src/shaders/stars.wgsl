struct VertexInput {
    @builtin(vertex_index) index: u32,
    @location(0) direction: vec3<f32>,
    @location(1) magnitude: f32,
    @location(2) color: vec4<f32>,
    @location(3) axis_x: vec3<f32>,
    @location(4) axis_y: vec3<f32>,
    @location(5) axis_z: vec3<f32>,
    @location(6) limiting_magnitude: f32,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) @interpolate(flat) light: vec3<f32>,
}

const FARTHEST_DEPTH: f32 = 2.0e-30;
const REFERENCE_HEIGHT: f32 = 1000.0;
const EXTINCTION_MAGNITUDES: f32 = 0.2;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let corner = vec2<f32>(
        f32(input.index & 1u) * 2.0 - 1.0,
        f32((input.index >> 1u) & 1u) * 2.0 - 1.0,
    );
    let direction = mat3x3<f32>(input.axis_x, input.axis_y, input.axis_z) * input.direction;
    let elevation = max(dot(direction, globals.local_up), 0.0);
    let air = min(1.0 / (elevation + 0.05), 12.0) * globals.sky;
    let magnitude = input.magnitude + EXTINCTION_MAGNITUDES * air;
    let visible = smoothstep(-0.5, 1.0, input.limiting_magnitude - magnitude);
    let level = 0.16 * pow(10.0, 0.22 * (6.5 - magnitude));

    let half_view = vec2<f32>(globals.tan_half_width, globals.tan_half_height);
    let half_pixels = half_view * globals.pixels_per_radian;
    let scale = max(half_pixels.y * 2.0 / REFERENCE_HEIGHT, 1.0);
    let radius = scale * (2.0 + 1.5 * log2(max(level, 0.6) / 0.6));

    var output: VertexOutput;
    let center = globals.view_projection * vec4<f32>(direction, 0.0);
    let offset = corner * radius / half_pixels * center.w;
    output.clip = vec4<f32>(center.xy + offset, FARTHEST_DEPTH * center.w, center.w);
    output.corner = corner;
    output.light = input.color.rgb * min(level, 1.6) * visible;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let distance_squared = dot(input.corner, input.corner);
    let glow = exp(-4.0 * distance_squared) * max(1.0 - distance_squared, 0.0);
    return vec4<f32>(input.light * glow, 0.0);
}
