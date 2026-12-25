const SURFACE_BIAS_PIXELS: f32 = 1.5;
const WAVES_STOP_AT_ICE: f32 = 0.9;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) texel: vec2<f32>,
    @location(1) up: vec3<f32>,
    @location(2) view_position: vec3<f32>,
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let local = local_position(input);
    let up = surface_up(input.tile_center, local);
    let position = input.tile_offset + (local + up * globals.sea_level);
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.clip.z *= 1.0 + SURFACE_BIAS_PIXELS / globals.pixels_per_radian;
    output.texel = texel_of(input.index);
    output.up = up;
    output.view_position = position;
    return output;
}

fn wave_normal(up: vec3<f32>, view_position: vec3<f32>, metres_per_pixel: f32) -> vec3<f32> {
    let facing = clamp(abs(dot(up, normalize(view_position))), 0.03, 1.0);
    let footprint = metres_per_pixel / facing;
    var slope = vec3<f32>(0.0);
    for (var index = 0u; index < 8u; index += 1u) {
        let wave = globals.waves[index];
        let number = length(wave.xyz);
        if number <= 0.0 {
            continue;
        }
        let visible = 1.0 - smoothstep(0.06, 0.2, footprint * number / 6.283185);
        let phase = dot(wave.xyz, view_position) + wave.w;
        slope += wave.xyz * (globals.wave_amplitude * cos(phase) * visible);
    }
    return normalize(up - (slope - up * dot(slope, up)));
}

fn sea_ice_light(up: vec3<f32>) -> vec3<f32> {
    if globals.uses_real_sun < 0.5 {
        return SEA_ICE_COLOR * ARTIFICIAL_LIGHT;
    }
    let elevation = dot(up, globals.sun_direction);
    return SEA_ICE_COLOR * mix(NIGHT_LIGHT, sunlight(elevation), day_amount(elevation));
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let surface = textureSample(surface_texture, surface_sampler, input.texel);
    let water = water_at(input.texel);
    let up = normalize(input.up);
    let ice = snow_and_sea_ice(up).y;
    let depth = globals.sea_level - surface.z * globals.exaggeration;
    let sea = smoothstep(0.25, 0.6, water.y);
    if depth <= 0.0 || sea <= 0.0 {
        discard;
    }
    let distance = length(input.view_position);
    var normal = up;
    if ice < WAVES_STOP_AT_ICE {
        normal = wave_normal(up, input.view_position, distance / globals.pixels_per_radian);
    }
    let thickness = 1.0 - exp(-depth / 12.0);
    let shelf = mix(SHALLOW_SEA_COLOR, vec3<f32>(0.012, 0.095, 0.19), smoothstep(2.0, 60.0, depth));
    let body = mix(shelf, vec3<f32>(0.006, 0.035, 0.11), smoothstep(100.0, 2500.0, depth));
    let water_light = water_color(body, up, normal, input.view_position);
    let color = with_haze(mix(water_light, sea_ice_light(up), ice), distance);
    let water_alpha = max(mix(0.45, 0.97, thickness), sky_amount(normal, input.view_position));
    let alpha = mix(water_alpha, 1.0, ice) * globals.sea * sea;
    return vec4<f32>(color * alpha, alpha);
}
