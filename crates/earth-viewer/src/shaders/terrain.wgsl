@group(1) @binding(0) var surface_texture: texture_2d<f32>;
@group(1) @binding(1) var surface_sampler: sampler;

struct VertexInput {
    @builtin(vertex_index) index: u32,
    @location(0) position: vec3<f32>,
    @location(1) height: f32,
    @location(3) tile_offset: vec3<f32>,
    @location(4) skirt: f32,
    @location(5) tile_center: vec3<f32>,
    @location(6) has_relief: f32,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) texel: vec2<f32>,
    @location(1) up: vec3<f32>,
    @location(2) view_position: vec3<f32>,
    @location(3) @interpolate(flat) has_relief: f32,
}

const MAX_SKIRT_M: f32 = 500000.0;
const SAMPLES: u32 = 257u;
const SURFACE_VERTICES: u32 = SAMPLES * SAMPLES;

fn grid_node(index: u32) -> vec2<u32> {
    if index < SURFACE_VERTICES {
        return vec2<u32>(index % SAMPLES, index / SAMPLES);
    }
    let skirt = index - SURFACE_VERTICES;
    let along = skirt % SAMPLES;
    switch skirt / SAMPLES {
        case 0u: { return vec2<u32>(along, 0u); }
        case 1u: { return vec2<u32>(along, SAMPLES - 1u); }
        case 2u: { return vec2<u32>(0u, along); }
        default: { return vec2<u32>(SAMPLES - 1u, along); }
    }
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = surface_up(input.tile_center, input.position);
    let skirt = select(
        0.0,
        min(input.skirt * globals.exaggeration, MAX_SKIRT_M),
        input.index >= SURFACE_VERTICES,
    );
    let lift = input.height * globals.exaggeration - skirt;
    let position = input.tile_offset + (input.position + up * lift);
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.texel = (vec2<f32>(grid_node(input.index)) + 0.5) / f32(SAMPLES);
    output.up = up;
    output.view_position = position;
    output.has_relief = input.has_relief;
    return output;
}

fn ocean_tint(depth: f32) -> vec3<f32> {
    let shelf = vec3<f32>(0.22, 0.52, 0.58);
    let slope = vec3<f32>(0.06, 0.25, 0.45);
    let plain = vec3<f32>(0.020, 0.095, 0.27);
    let trench = vec3<f32>(0.022, 0.015, 0.105);
    var color = mix(shelf, slope, smoothstep(0.0, 1500.0, depth));
    color = mix(color, plain, smoothstep(1500.0, 5000.0, depth));
    return mix(color, trench, smoothstep(5500.0, 9500.0, depth));
}

fn land_tint(height: f32) -> vec3<f32> {
    let lowland = vec3<f32>(0.10, 0.27, 0.065);
    let upland = vec3<f32>(0.42, 0.33, 0.12);
    let mountain = vec3<f32>(0.33, 0.19, 0.105);
    let summit = vec3<f32>(0.45, 0.40, 0.37);
    var color = mix(lowland, upland, smoothstep(80.0, 1300.0, height));
    color = mix(color, mountain, smoothstep(1500.0, 3500.0, height));
    return mix(color, summit, smoothstep(4000.0, 6000.0, height));
}

fn slope_contrast(normal: vec3<f32>, up: vec3<f32>, light: vec3<f32>, gain: f32) -> f32 {
    return clamp(1.0 + gain * (dot(normal, light) - dot(up, light)), 0.35, 2.0);
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let up = normalize(input.up);
    let distance = length(input.view_position);
    let surface = textureSample(surface_texture, surface_sampler, input.texel);
    let height = surface.z;
    let toward_east = vec3<f32>(-up.y, up.x, 0.0);
    let east = toward_east / max(length(toward_east), 0.00001);
    let gradient = east * surface.x + cross(up, east) * surface.y;
    let normal = normalize(up - gradient * globals.exaggeration);
    let metres_per_pixel = distance / globals.pixels_per_radian;
    let gain = clamp(1.3 * pow(max(metres_per_pixel, 1.0) / 60.0, 0.45), 1.3, 9.0);
    var tint = land_tint(height);
    if height < 0.0 {
        tint = ocean_tint(-height);
    }
    if input.has_relief < 0.5 {
        tint = vec3<f32>(0.22, 0.24, 0.27);
    }

    let relief = slope_contrast(normal, up, globals.relief_light, gain);
    var light = vec3<f32>(1.15 * relief);
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(up, globals.sun_direction);
        let day = smoothstep(-0.10, 0.10, elevation);
        let level = 0.32 + 1.05 * pow(max(elevation, 0.0), 0.6);
        let warmth = mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        let direct = max(1.0 + gain * (dot(normal, globals.sun_direction) - elevation), 0.0);
        let sunlit = level * warmth * min(0.72 * direct + 0.28 * relief, 2.0);
        let night = vec3<f32>(0.065, 0.085, 0.16) * relief;
        light = mix(night, sunlit, day);
    }
    return vec4<f32>(with_haze(tint * light, distance), 1.0);
}
