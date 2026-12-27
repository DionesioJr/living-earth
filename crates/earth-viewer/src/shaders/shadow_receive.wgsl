struct Shadows {
    matrices: array<mat4x4<f32>, 3>,
    direction: vec3<f32>,
    strength: f32,
    texels: vec3<f32>,
    count: f32,
    softness: f32,
}

@group(0) @binding(3) var<uniform> shadows: Shadows;
@group(0) @binding(4) var shadow_maps: texture_depth_2d_array;
@group(0) @binding(5) var shadow_sampler: sampler_comparison;

const SHADOW_SHADE: vec3<f32> = vec3<f32>(0.44, 0.51, 0.66);
const BLEND_FROM: f32 = 0.82;
const BLEND_TO: f32 = 0.98;

fn shadow_compare(uv: vec2<f32>, depth: f32, cascade: u32) -> f32 {
    return textureSampleCompareLevel(shadow_maps, shadow_sampler, uv, cascade, depth);
}

fn castano_filtered(at: vec2<f32>, depth: f32, cascade: u32) -> f32 {
    let size = vec2<f32>(textureDimensions(shadow_maps));
    let texel = 1.0 / size;
    let uv = at * size;
    var base = floor(uv + 0.5);
    let s = uv.x + 0.5 - base.x;
    let t = uv.y + 0.5 - base.y;
    base = (base - 0.5) * texel;
    let u = vec3<f32>(4.0 - 3.0 * s, 7.0, 1.0 + 3.0 * s);
    let v = vec3<f32>(4.0 - 3.0 * t, 7.0, 1.0 + 3.0 * t);
    let x = vec3<f32>((3.0 - 2.0 * s) / u.x - 2.0, (3.0 + s) / u.y, s / u.z + 2.0) * texel.x;
    let y = vec3<f32>((3.0 - 2.0 * t) / v.x - 2.0, (3.0 + t) / v.y, t / v.z + 2.0) * texel.y;
    var sum = 0.0;
    for (var row = 0; row < 3; row++) {
        for (var column = 0; column < 3; column++) {
            sum += u[column] * v[row]
                * shadow_compare(base + vec2<f32>(x[column], y[row]), depth, cascade);
        }
    }
    return sum / 144.0;
}

fn cascade_clip(position: vec3<f32>, normal: vec3<f32>, cascade: u32) -> vec3<f32> {
    let texel = shadows.texels[cascade];
    let lifted = position + normal * texel * 1.8 + shadows.direction * (texel + 0.05);
    return (shadows.matrices[cascade] * vec4<f32>(lifted, 1.0)).xyz;
}

fn cascade_edge(clip: vec3<f32>) -> f32 {
    if clip.z <= 0.0 || clip.z >= 1.0 {
        return 1.0;
    }
    return max(abs(clip.x), abs(clip.y));
}

fn map_visibility(clip: vec3<f32>, cascade: u32) -> f32 {
    let uv = clip.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if shadows.softness > 0.5 {
        return castano_filtered(uv, clip.z, cascade);
    }
    return shadow_compare(uv, clip.z, cascade);
}

fn shadow_visibility(position: vec3<f32>, normal: vec3<f32>) -> vec2<f32> {
    let count = u32(shadows.count);
    for (var cascade = 0u; cascade < count; cascade++) {
        let clip = cascade_clip(position, normal, cascade);
        let edge = cascade_edge(clip);
        if edge >= BLEND_TO {
            continue;
        }
        var visible = map_visibility(clip, cascade);
        var coverage = 1.0;
        if edge > BLEND_FROM {
            let blend = (edge - BLEND_FROM) / (BLEND_TO - BLEND_FROM);
            var beyond = 1.0;
            var next_coverage = 0.0;
            if cascade + 1u < count {
                let next = cascade_clip(position, normal, cascade + 1u);
                if cascade_edge(next) < BLEND_TO {
                    beyond = map_visibility(next, cascade + 1u);
                    next_coverage = 1.0;
                }
            }
            visible = mix(visible, beyond, blend);
            coverage = mix(1.0, next_coverage, blend);
        }
        return vec2<f32>(visible, coverage);
    }
    return vec2<f32>(1.0, 0.0);
}

fn shadow_coverage(position: vec3<f32>) -> f32 {
    if shadows.strength <= 0.0 {
        return 0.0;
    }
    return shadow_visibility(position, vec3<f32>(0.0)).y;
}

fn lit_at(position: vec3<f32>) {
    if lit_place.w > 0.0 {
        return;
    }
    lit_place = vec4<f32>(position, 1.0);
    cloud_over = cloud_shadow(position);
}

fn sun_visibility(position: vec3<f32>, normal: vec3<f32>) -> f32 {
    let facing = smoothstep(0.0, 0.15, dot(normal, shadows.direction));
    var hidden = 0.0;
    if shadows.strength * facing > 0.0 {
        hidden = shadows.strength * facing * (1.0 - shadow_visibility(position, normal).x);
    }
    lit_at(position);
    var over = cloud_over;
    if any(position != lit_place.xyz) {
        over = cloud_shadow(position);
    }
    let clouded = over * smoothstep(0.0, 0.15, dot(normal, cloud_shade.sun.xyz));
    return (1.0 - hidden) * (1.0 - clouded);
}
