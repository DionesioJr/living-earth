const RIVER_COLOR: vec3<f32> = vec3<f32>(0.035, 0.135, 0.175);
const SHALLOW_SEA_COLOR: vec3<f32> = vec3<f32>(0.06, 0.34, 0.38);
const NIGHT_SKY_REFLECTION: vec3<f32> = vec3<f32>(0.016, 0.032, 0.065);
const MOON_COLOR: vec3<f32> = vec3<f32>(0.55, 0.65, 0.85);

fn sky_amount(normal: vec3<f32>, view_position: vec3<f32>) -> f32 {
    let facing = clamp(-dot(normal, normalize(view_position)), 0.0, 1.0);
    return min(0.03 + 0.97 * pow(1.0 - facing, 5.0), 0.45);
}

fn highlight(normal: vec3<f32>, view_position: vec3<f32>, light: vec3<f32>, sharpness: f32) -> f32 {
    let half_way = normalize(light - normalize(view_position));
    return pow(max(dot(normal, half_way), 0.0), sharpness);
}

fn water_color(body: vec3<f32>, up: vec3<f32>, normal: vec3<f32>, view_position: vec3<f32>) -> vec3<f32> {
    let reflection = sky_amount(normal, view_position);
    if globals.uses_real_sun < 0.5 {
        return mix(body, globals.haze_color, reflection);
    }
    let elevation = dot(up, globals.sun_direction);
    let day = smoothstep(-0.10, 0.10, elevation);
    let warmth = mix(vec3<f32>(1.0, 0.70, 0.45), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
    let lit = body * warmth * (0.25 + 0.9 * max(elevation, 0.0));
    let sun_glint = warmth * highlight(normal, view_position, globals.sun_direction, 220.0)
        * smoothstep(-0.02, 0.05, elevation)
        * (1.0 - smoothstep(20000.0, 200000.0, length(view_position)));
    let sunlit = mix(lit, globals.haze_color, reflection) + sun_glint * 0.8;
    let moon_up = smoothstep(-0.05, 0.15, dot(up, globals.moon_direction)) * globals.moon_light;
    let moon_glint = highlight(normal, view_position, globals.moon_direction, 90.0) * 0.35;
    let night = NIGHT_SKY_REFLECTION * (0.7 + 2.0 * reflection)
        + MOON_COLOR * moon_up * (0.022 + moon_glint);
    return mix(night, sunlit, day);
}
