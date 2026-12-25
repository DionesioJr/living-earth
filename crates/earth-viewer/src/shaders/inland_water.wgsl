const SHELTER: f32 = 0.6;

fn inland_water(body: vec3<f32>, up: vec3<f32>, view_position: vec3<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let surface = surface_of(ocean_place(view_position), dx, dy, 1);
    let variance = surface.variance * SHELTER * SHELTER;
    let normal = wave_normal(up, surface.slope * SHELTER);
    let view = -normalize(view_position);
    let facing = max(dot(normal, view), max(dot(up, view), 0.02) * 0.5);
    let spread = sqrt(variance);
    let fresnel = WATER_F0 + (1.0 - WATER_F0)
        * pow(1.0 - facing, 5.0 * exp(-2.69 * spread)) / (1.0 + 22.7 * pow(spread, 1.5));
    var color = mix(body * light_on_water(up), reflected_sky(reflect(-view, normal), up, spread), fresnel);
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(up, globals.sun_direction);
        let warmth = mix(vec3<f32>(1.0, 0.55, 0.25), vec3<f32>(1.0, 0.93, 0.82), smoothstep(0.0, 0.30, elevation));
        let sun = glitter(normal, view, globals.sun_direction, variance) * smoothstep(-0.02, 0.05, elevation);
        let moon = glitter(normal, view, globals.moon_direction, variance)
            * smoothstep(-0.02, 0.10, dot(up, globals.moon_direction))
            * pow(globals.moon_light, 3.0) * (1.0 - day_amount(elevation));
        color += warmth * min(sun * 1.5, 1.8) + MOON_COLOR * min(moon * 0.28, 0.55);
    }
    return color;
}
