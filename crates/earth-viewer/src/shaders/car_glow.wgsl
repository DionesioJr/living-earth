struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) kind: f32,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) kind: f32,
}

const SURFACE_BIAS_PIXELS: f32 = 2.5;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(input.position, 1.0);
    output.clip.z *= 1.0 + SURFACE_BIAS_PIXELS / globals.pixels_per_radian;
    output.view_position = input.position;
    output.color = input.color;
    output.kind = input.kind;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    if input.kind > 0.5 {
        return input.color;
    }
    let up = normalize(globals.local_up);
    var strength = 1.0;
    if globals.uses_real_sun > 0.5 {
        let shade = cast_shadow(input.view_position, up).g;
        let elevation = dot(up, globals.sun_direction);
        strength = mix(0.6, 1.0, smoothstep(0.0, 0.2, elevation) * smoothstep(0.6, 1.0, shade));
    }
    return vec4<f32>(0.0, 0.0, 0.0, input.color.a * strength);
}
