struct Box {
    @location(0) center: vec3<f32>,
    @location(1) east: vec3<f32>,
    @location(2) north: vec3<f32>,
    @location(3) up: vec3<f32>,
}

const CORNERS: array<vec3<f32>, 14> = array<vec3<f32>, 14>(
    vec3<f32>(-1.0, 1.0, 1.0), vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(-1.0, -1.0, 1.0), vec3<f32>(1.0, -1.0, 1.0),
    vec3<f32>(1.0, -1.0, -1.0), vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(1.0, 1.0, -1.0), vec3<f32>(-1.0, 1.0, 1.0),
    vec3<f32>(-1.0, 1.0, -1.0), vec3<f32>(-1.0, -1.0, 1.0), vec3<f32>(-1.0, -1.0, -1.0), vec3<f32>(1.0, -1.0, -1.0),
    vec3<f32>(-1.0, 1.0, -1.0), vec3<f32>(1.0, 1.0, -1.0)
);

@vertex
fn vertex_main(@builtin(vertex_index) index: u32, box: Box) -> @builtin(position) vec4<f32> {
    let corner = CORNERS[index];
    let position = box.center + box.east * corner.x + box.north * corner.y + box.up * corner.z;
    return globals.view_projection * vec4<f32>(position, 1.0);
}

@fragment
fn fragment_main() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}
