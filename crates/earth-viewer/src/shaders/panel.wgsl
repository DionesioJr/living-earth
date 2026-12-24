struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vertex_main(
    @builtin(vertex_index) index: u32,
    @location(0) area: vec4<f32>,
    @location(1) color: vec4<f32>,
) -> VertexOutput {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    var output: VertexOutput;
    output.clip = vec4<f32>(mix(area.xy, area.zw, corner), 0.0, 1.0);
    output.color = color;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return input.color;
}
