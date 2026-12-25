const SURFACE_BIAS_PIXELS: f32 = 1.5;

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

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let surface = textureSample(surface_texture, surface_sampler, input.texel);
    let water = water_at(input.texel);
    let depth = globals.sea_level - surface.z * globals.exaggeration;
    let sea = smoothstep(0.25, 0.6, water.y);
    if depth <= 0.0 || sea <= 0.0 {
        discard;
    }
    let up = normalize(input.up);
    let distance = length(input.view_position);
    let normal = wave_normal(up, input.view_position, distance / globals.pixels_per_radian);
    let thickness = 1.0 - exp(-depth / 12.0);
    let shelf = mix(SHALLOW_SEA_COLOR, vec3<f32>(0.012, 0.095, 0.19), smoothstep(2.0, 60.0, depth));
    let body = mix(shelf, vec3<f32>(0.006, 0.035, 0.11), smoothstep(100.0, 2500.0, depth));
    let color = with_haze(water_color(body, up, normal, input.view_position), distance);
    let alpha = max(mix(0.45, 0.97, thickness), sky_amount(normal, input.view_position)) * globals.sea * sea;
    return vec4<f32>(color * alpha, alpha);
}
