@vertex
fn vertex_main(@location(0) position: vec3<f32>, @location(9) offset: vec3<f32>) -> @builtin(position) vec4<f32> {
    return globals.view_projection * vec4<f32>(position + offset, 1.0);
}
