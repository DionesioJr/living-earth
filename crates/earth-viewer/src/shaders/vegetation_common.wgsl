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

const TALLEST_TREE_M: f32 = 64.0;
const WIDEST_CROWN_RADIUS_M: f32 = 32.0;
const CROWN_OVERLAP: f32 = 0.96;
const VARIANTS: u32 = 5u;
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

fn crown_tint(variation: f32) -> vec3<f32> {
    let hue = fract(variation * 7.31);
    let value = fract(variation * 3.17);
    return mix(vec3<f32>(0.86, 0.95, 0.94), vec3<f32>(1.18, 1.08, 0.86), hue) * mix(0.82, 1.14, value);
}


fn crossfade(shown: vec2<f32>) -> f32 {
    return min(clamp(shown.x * 2.0, 0.0, 1.0), clamp((1.0 - shown.y) * 2.0, 0.0, 1.0));
}
