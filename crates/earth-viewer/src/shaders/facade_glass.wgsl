@group(1) @binding(6) var facade_probe: texture_2d<f32>;

const CLOUD_HEIGHT_M: f32 = 1500.0;
const CLOUD_SUNLIT: f32 = 0.6;
const PROBE_CELLS: f32 = 256.0;
const PROBE_CELL_M: f32 = 2.0;
const PROBE_LIFT_M: f32 = 64.0;
const PROBE_STEPS: u32 = 16u;

fn clear_sky(direction: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
    let height = dot(direction, up);
    if globals.physical_sky > 0.5 {
        let level = direction - up * min(height - 0.01, 0.0);
        return sky_radiance(normalize(level));
    }
    return mix(globals.haze_color, open_sky_light(up, up) * PER_PI, smoothstep(0.0, 0.55, height));
}

fn mirrored_clouds(sky: vec3<f32>, position: vec3<f32>, direction: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
    if cloud_shade.up.w <= 0.0 {
        return sky;
    }
    let climb = dot(direction, cloud_shade.up.xyz);
    if climb <= 0.02 {
        return sky;
    }
    let sun = cloud_shade.sun.xyz;
    let sun_climb = max(dot(sun, cloud_shade.up.xyz), 0.08);
    let towards = direction / max(climb, 0.06) - sun / sun_climb;
    let cover = smoothstep(0.02, 0.6, cloud_shadow(position + towards * CLOUD_HEIGHT_M) / cloud_shade.up.w);
    let white = (sun_beam(up) * CLOUD_SUNLIT + open_sky_light(up, up)) * PER_PI;
    return mix(sky, white, cover * smoothstep(0.02, 0.15, climb));
}

fn neighbour(position: vec3<f32>, direction: vec3<f32>, up: vec3<f32>) -> vec4<f32> {
    if facade_settings.probe_offset.w < 0.5 {
        return vec4<f32>(0.0);
    }
    let start = position - facade_settings.probe_offset.xyz;
    var travelled = 2.5;
    for (var step = 0u; step < PROBE_STEPS; step += 1u) {
        let point = start + direction * travelled;
        let cell = vec2<f32>(dot(point, facade_settings.probe_east.xyz), dot(point, facade_settings.probe_north.xyz)) / PROBE_CELL_M + 0.5 * PROBE_CELLS;
        if any(cell < vec2<f32>(0.0)) || any(cell >= vec2<f32>(PROBE_CELLS)) {
            break;
        }
        let texel = textureLoad(facade_probe, vec2<i32>(cell), 0);
        let top = texel.a * 255.0 - PROBE_LIFT_M;
        let height = dot(point, up);
        if texel.a > 0.0 && height < top {
            let storey = fract(height / 3.0);
            let openings = smoothstep(0.3, 0.4, storey) * (1.0 - smoothstep(0.75, 0.85, storey));
            let towards_eye = normalize(up * 0.25 - direction);
            let lit = texel.rgb * (1.0 - 0.35 * openings) * surface_light(towards_eye, up, 1.0);
            return vec4<f32>(lit, 1.0);
        }
        travelled += max(2.5, travelled * 0.2);
    }
    return vec4<f32>(0.0);
}

fn reflected_scene(position: vec3<f32>, direction: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
    let height = dot(direction, up);
    let sky = mirrored_clouds(clear_sky(direction, up), position, direction, up);
    let side = direction - up * height;
    let turn = atan2(side.x + side.z, side.y) * 9.0;
    let ground_light = surface_light(up, up, 1.0);
    let street = vec3<f32>(0.30, 0.28, 0.24) * ground_light;
    let green = vec3<f32>(0.13, 0.19, 0.09) * ground_light;
    let foliage = smoothstep(0.15, 0.75, sin(turn * 1.9) * sin(turn * 0.7 + 2.0) + 0.25 * sin(turn * 6.3));
    let ground = mix(street, green, foliage * (1.0 - smoothstep(0.0, 0.5, -height)));
    var skyline = -0.02;
    if facade_settings.probe_offset.w < 0.5 {
        skyline = 0.07 + 0.08 * sin(turn) * sin(turn * 2.7 + 1.3);
    }
    let seen = mix(ground, sky, smoothstep(skyline - 0.03, skyline + 0.03, height));
    let near = neighbour(position, direction, up);
    return mix(seen, near.rgb, near.a);
}
