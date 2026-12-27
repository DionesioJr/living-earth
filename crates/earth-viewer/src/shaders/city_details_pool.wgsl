const POOL_STRENGTH: f32 = 4.0;
const POOL_TINT: vec3<f32> = vec3<f32>(1.0, 0.9, 0.74);

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let night = lamps_on(input.up);
    let left = 1.0 - lamp_cover(input.view_position);
    let falloff = max(1.0 - input.from_centre, 0.0);
    let through = haze_through(input.view_position);
    return vec4<f32>(POOL_TINT * through * (falloff * falloff * POOL_STRENGTH * night * left), 0.0);
}
