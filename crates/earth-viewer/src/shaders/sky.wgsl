struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) screen: vec2<f32>,
}

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    let screen = vec2<f32>(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0);
    var output: VertexOutput;
    output.clip = vec4<f32>(screen, 0.5, 1.0);
    output.screen = screen;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let ray = normalize(
        globals.camera_forward
            + globals.camera_right * input.screen.x * globals.tan_half_width
            + globals.camera_up * input.screen.y * globals.tan_half_height,
    );
    let elevation = clamp(dot(ray, globals.local_up), 0.0, 1.0);
    let zenith = vec3<f32>(0.06, 0.19, 0.50) * mix(0.012, 1.0, globals.daylight);
    let color = mix(zenith, globals.haze_color, pow(1.0 - elevation, 5.0));
    return vec4<f32>(color * globals.sky, globals.sky);
}
