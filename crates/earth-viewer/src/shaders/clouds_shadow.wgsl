struct CloudShade {
    east: vec4<f32>,
    north: vec4<f32>,
    up: vec4<f32>,
    sun: vec4<f32>,
    offset: vec4<f32>,
}

@group(0) @binding(15) var cloud_shade_map: texture_2d<f32>;
@group(0) @binding(16) var<uniform> cloud_shade: CloudShade;
@group(0) @binding(17) var cloud_shade_sampler: sampler;

fn cloud_shadow(position: vec3<f32>) -> f32 {
    if cloud_shade.up.w <= 0.0 {
        return 0.0;
    }
    let point = position + cloud_shade.offset.xyz;
    var level = vec2<f32>(dot(point, cloud_shade.east.xyz), dot(point, cloud_shade.north.xyz));
    let height = dot(point, cloud_shade.up.xyz) + cloud_shade.north.w + dot(level, level) / 12756274.0;
    let slide = max(height - cloud_shade.sun.w, 0.0) / max(dot(cloud_shade.sun.xyz, cloud_shade.up.xyz), 0.08);
    level -= vec2<f32>(dot(cloud_shade.sun.xyz, cloud_shade.east.xyz), dot(cloud_shade.sun.xyz, cloud_shade.north.xyz)) * slide;
    let scaled = level / cloud_shade.east.w;
    let warped = sign(scaled) * sqrt(abs(scaled));
    let reach = max(abs(warped.x), abs(warped.y));
    if reach >= 1.0 {
        return 0.0;
    }
    let hidden = textureSampleLevel(cloud_shade_map, cloud_shade_sampler, warped * 0.5 + 0.5, 0.0).x;
    return hidden * cloud_shade.up.w * (1.0 - smoothstep(0.85, 1.0, reach));
}
