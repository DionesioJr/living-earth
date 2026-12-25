@group(0) @binding(6) var sky_view_lut: texture_2d_array<f32>;
@group(0) @binding(7) var sky_view_sampler: sampler;

fn sky_azimuth_cosine(ray: vec3<f32>, light: vec3<f32>) -> f32 {
    let up = globals.local_up;
    let level_ray = ray - up * dot(ray, up);
    let level_light = light - up * dot(light, up);
    let lengths = length(level_ray) * length(level_light);
    if lengths < 1.0e-5 {
        return 1.0;
    }
    return dot(level_ray, level_light) / lengths;
}

fn sky_radiance(ray: vec3<f32>) -> vec3<f32> {
    let radius = globals.view_radius;
    let horizon = cos(AIR_PI - air_horizon_angle(radius));
    let zenith_cosine = max(dot(ray, globals.local_up), horizon + 0.002);
    let sun_uv = air_sky_uv(radius, zenith_cosine, sky_azimuth_cosine(ray, globals.sky_sun));
    var radiance = textureSampleLevel(sky_view_lut, sky_view_sampler, sun_uv, 0, 0.0).rgb;
    if globals.moon_strength > 0.0 {
        let moon_uv = air_sky_uv(radius, zenith_cosine, sky_azimuth_cosine(ray, globals.moon_direction));
        radiance += textureSampleLevel(sky_view_lut, sky_view_sampler, moon_uv, 1, 0.0).rgb * AIR_MOON_TINT * globals.moon_strength;
    }
    let sun_cosine = dot(globals.sky_sun, globals.local_up);
    return air_tone(radiance, globals.sky_exposure) + air_night(zenith_cosine, sun_cosine);
}
