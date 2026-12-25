struct Settings {
    mip_bias: f32,
}

@group(1) @binding(0) var leaf_color: texture_2d_array<f32>;
@group(1) @binding(1) var leaf_normal: texture_2d_array<f32>;
@group(1) @binding(2) var bark_color: texture_2d_array<f32>;
@group(1) @binding(3) var bark_normal: texture_2d_array<f32>;
@group(1) @binding(4) var impostor_color: texture_2d_array<f32>;
@group(1) @binding(5) var impostor_normal: texture_2d_array<f32>;
@group(1) @binding(6) var leaf_sampler: sampler;
@group(1) @binding(7) var bark_sampler: sampler;
@group(1) @binding(8) var<uniform> settings: Settings;

const HALF_TURN: f32 = 3.14159265;
const TALLEST_TREE_M: f32 = 64.0;
const WIDEST_CROWN_RADIUS_M: f32 = 32.0;
const CROWN_OVERLAP: f32 = 0.96;
const VARIANTS: u32 = 3u;
const ASPECT: f32 = 2.2;
const BOUND: f32 = 1.4;

fn turned(vector: vec3<f32>, turn: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(vector.x * turn.x - vector.y * turn.y, vector.x * turn.y + vector.y * turn.x, vector.z);
}

fn faded(distance: f32, fade: vec4<f32>) -> vec2<f32> {
    return vec2<f32>(
        clamp((distance - fade.x) / fade.y, 0.0, 1.0),
        clamp((distance - fade.z) / fade.w, 0.0, 1.0),
    );
}

fn screen_noise(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

fn crown_tint(variation: f32) -> vec3<f32> {
    let hue = fract(variation * 7.31);
    let value = fract(variation * 3.17);
    return mix(vec3<f32>(0.86, 0.95, 0.94), vec3<f32>(1.18, 1.08, 0.86), hue) * mix(0.82, 1.14, value);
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
    let sky_view = (0.66 + 0.34 * dot(normal, up)) * shade;
    if globals.uses_real_sun <= 0.5 {
        let relief = max(dot(normal, globals.relief_light), 0.0);
        return albedo * (0.6 * shade + 0.85 * relief * mix(1.0, shade, 0.6));
    }
    let sun = globals.sun_direction;
    let elevation = dot(up, sun);
    let day = daylight_on(up);
    let above = smoothstep(-0.02, 0.05, elevation);
    let warmth = mix(vec3<f32>(1.0, 0.62, 0.36), vec3<f32>(1.0, 0.96, 0.90), smoothstep(0.0, 0.4, elevation));
    let facing = dot(normal, sun);
    let wrapped = clamp((facing + 0.35) / 1.35, 0.0, 1.0);
    let direct = mix(max(facing, 0.0), wrapped, is_leaf) * above * mix(1.0, shade, 0.75);
    let view = normalize(view_position);
    let against = pow(max(dot(view, sun), 0.0), 4.0);
    let through = is_leaf * above * (0.3 * max(-facing, 0.0) + 0.7 * against) * (0.3 + 0.7 * shade);
    let gloss = is_leaf * above * shade * 0.05 * pow(max(dot(reflect(view, normal), sun), 0.0), 14.0);
    let sky = vec3<f32>(0.46, 0.55, 0.68) * sky_view;
    let sunlit = albedo * (sky + warmth * 1.55 * direct)
        + albedo * warmth * vec3<f32>(1.5, 1.7, 0.4) * through
        + warmth * gloss;
    let shadow = cast_shadow(view_position + sun * height * mix(0.1, 0.45, is_leaf), up);
    return mix(albedo * vec3<f32>(0.065, 0.085, 0.16) * sky_view, sunlit, day) * shadow;
}
