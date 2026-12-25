const POOL_STRENGTH: f32 = 0.3;

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var night = 0.0;
    if globals.uses_real_sun > 0.5 {
        night = 1.0 - smoothstep(-0.04, 0.12, dot(input.up, globals.sun_direction));
    }
    let falloff = max(1.0 - input.from_centre, 0.0);
    let through = exp(-length(input.view_position) * globals.air_extinction);
    return vec4<f32>(input.albedo * through * (falloff * falloff * POOL_STRENGTH * night), 0.0);
}
