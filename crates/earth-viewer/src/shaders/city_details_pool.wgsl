const POOL_STRENGTH: f32 = 0.3;

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let night = lamps_on(input.up);
    let strength = min(globals.lamp_unit * globals.exposure, 1.0);
    let falloff = max(1.0 - input.from_centre, 0.0);
    let through = haze_through(input.view_position);
    return vec4<f32>(input.albedo * through * (falloff * falloff * POOL_STRENGTH * night * strength), 0.0);
}
