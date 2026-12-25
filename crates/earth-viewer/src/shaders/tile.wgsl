@group(0) @binding(1) var snow_texture: texture_cube<f32>;
@group(0) @binding(2) var snow_sampler: sampler;
@group(1) @binding(0) var surface_texture: texture_2d<f32>;
@group(1) @binding(1) var surface_sampler: sampler;
@group(1) @binding(2) var water_texture: texture_2d<f32>;
@group(1) @binding(3) var cover_texture: texture_2d<f32>;

struct VertexInput {
    @builtin(vertex_index) index: u32,
    @location(0) packed: vec4<f32>,
    @location(3) tile_offset: vec3<f32>,
    @location(4) skirt: f32,
    @location(5) tile_center: vec3<f32>,
    @location(6) has_relief: f32,
    @location(7) tile_east: vec3<f32>,
    @location(8) tile_north: vec3<f32>,
    @location(9) tile_up: vec3<f32>,
}

const SAMPLES: u32 = 257u;
const SURFACE_VERTICES: u32 = SAMPLES * SAMPLES;

fn cell_fraction(texel: vec2<f32>) -> vec2<f32> {
    return (texel * f32(SAMPLES) - 0.5) / f32(SAMPLES - 1u);
}

fn water_at(texel: vec2<f32>) -> vec2<f32> {
    return textureSample(water_texture, surface_sampler, cell_fraction(texel)).rg;
}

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

fn local_position(input: VertexInput) -> vec3<f32> {
    return input.tile_east * input.packed.x
        + input.tile_north * input.packed.y
        + input.tile_up * input.packed.z;
}

fn texel_of(index: u32) -> vec2<f32> {
    return (vec2<f32>(grid_node(index)) + 0.5) / f32(SAMPLES);
}

const SNOW_COLOR: vec3<f32> = vec3<f32>(0.70, 0.73, 0.77);
const SEA_ICE_COLOR: vec3<f32> = vec3<f32>(0.56, 0.65, 0.71);
const ARTIFICIAL_LIGHT: f32 = 1.15;
const NIGHT_LIGHT: vec3<f32> = vec3<f32>(0.065, 0.085, 0.16);

fn snow_and_sea_ice(up: vec3<f32>) -> vec2<f32> {
    if globals.snow_amount + globals.sea_ice_amount <= 0.0 {
        return vec2<f32>(0.0);
    }
    return textureSample(snow_texture, snow_sampler, up).rg
        * vec2<f32>(globals.snow_amount, globals.sea_ice_amount);
}

fn day_amount(elevation: f32) -> f32 {
    return smoothstep(-0.10, 0.10, elevation);
}

fn sunlight(elevation: f32) -> vec3<f32> {
    let level = 0.32 + 1.05 * pow(max(elevation, 0.0), 0.6);
    return level * mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
}
