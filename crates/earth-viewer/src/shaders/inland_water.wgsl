const SHELTER: f32 = 0.75;
const SUN_SPREAD: f32 = 0.004;

struct Mirror {
    color: vec3<f32>,
    normal: vec3<f32>,
    fresnel: f32,
    variance: f32,
}

fn inland_mirror(usual: vec3<f32>, up: vec3<f32>, view_position: vec3<f32>, dx: vec2<f32>, dy: vec2<f32>, visible: f32) -> Mirror {
    let water = region_water(view_position);
    let body = water_body(usual, water);
    let surface = surface_of(warped_place(view_position), dx, dy, 1);
    let rough = SHELTER * sea_roughness(view_position, water);
    let relief = wave_relief(view_position, water, region.north.w);
    let variance = surface.variance * rough * rough;
    let normal = wave_normal(up, surface.slope * rough + relief.yz);
    let view = -normalize(view_position);
    let facing = max(dot(normal, view), max(dot(up, view), 0.02) * 0.5);
    let spread = sqrt(variance);
    let fresnel = WATER_F0 + (1.0 - WATER_F0)
        * pow(1.0 - facing, 5.0 * exp(-2.69 * spread)) / (1.0 + 22.7 * pow(spread, 1.5));
    var color = mix(body * light_on_water(up, visible), reflected_sky(reflect(-view, normal), up, spread), fresnel);
    if globals.uses_real_sun > 0.5 {
        let sun = min(glitter(normal, view, globals.sun_direction, variance + SUN_SPREAD), GLITTER_PEAK);
        let moon = min(glitter(normal, view, globals.moon_direction, variance), GLITTER_PEAK);
        color += (sun_beam(up) * sun * sun_sparkle(view_position) + moon_beam(up) * moon) * visible;
    }
    return Mirror(color, normal, fresnel, variance);
}
