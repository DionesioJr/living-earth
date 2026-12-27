const HALF_TURN: f32 = 3.14159265;
const MOST_LIGHT_THROUGH_A_LEAF: f32 = 0.45;

fn screen_noise(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

fn daylight_on(up: vec3<f32>) -> f32 {
    if globals.uses_real_sun > 0.5 {
        return smoothstep(-0.10, 0.10, dot(up, globals.sun_direction));
    }
    return 1.0;
}

fn lit(
    view_position: vec3<f32>,
    normal: vec3<f32>,
    up: vec3<f32>,
    albedo: vec3<f32>,
    shade: f32,
    is_leaf: f32,
    height: f32,
) -> vec3<f32> {
    lit_at(view_position);
    let sky_view = (0.66 + 0.34 * dot(normal, up)) * shade;
    if globals.uses_real_sun <= 0.5 {
        let relief = max(dot(normal, globals.relief_light), 0.0);
        let dome = sky_light(up, up) * 2.0 * shade;
        return albedo * (dome + sun_beam(up) * relief * mix(1.0, shade, 0.6)) * PER_PI;
    }
    var sun = light_direction();
    if sun_sine(up) < 0.0 {
        sun = globals.moon_direction;
    }
    let beam = (sun_beam(up) + moon_beam(up)) * PER_PI;
    let facing = dot(normal, sun);
    let wrapped = clamp((facing + 0.35) / 1.35, 0.0, 1.0);
    let direct = mix(max(facing, 0.0), wrapped, is_leaf) * mix(1.0, shade, 0.75);
    let view = normalize(view_position);
    let against = pow(max(dot(view, sun), 0.0), 4.0);
    let through = is_leaf * (0.3 * max(-facing, 0.0) + 0.7 * against) * (0.3 + 0.7 * shade);
    let gloss = is_leaf * shade * 0.05 * pow(max(dot(reflect(view, normal), sun), 0.0), 14.0);
    let clear_of_self = max(height * mix(0.12, 0.45, is_leaf), mix(1.4, 0.0, is_leaf));
    let visible = sun_visibility(view_position + sun * clear_of_self, up);
    let crossing = min(vec3<f32>(1.5, 1.7, 0.4) * through, vec3<f32>(MOST_LIGHT_THROUGH_A_LEAF));
    let sunlit = albedo * (direct + crossing) + vec3<f32>(gloss);
    return albedo * sky_light(normal, up) * PER_PI * shade + beam * sunlit * visible;
}
