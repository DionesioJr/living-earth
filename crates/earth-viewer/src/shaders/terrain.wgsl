struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) texel: vec2<f32>,
    @location(1) up: vec3<f32>,
    @location(2) view_position: vec3<f32>,
    @location(3) @interpolate(flat) has_relief: f32,
}

const MAX_SKIRT_M: f32 = 500000.0;
const SHADOW_LOST_ON_WATER: f32 = 0.8;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let local = local_position(input);
    let up = surface_up(input.tile_center, local);
    let skirt = select(
        0.0,
        min(input.skirt * globals.exaggeration, MAX_SKIRT_M),
        input.index >= SURFACE_VERTICES,
    );
    let texel = textureLoad(surface_texture, grid_node(input.index), 0);
    let height = texel.z + texel.w;
    let lift = height * globals.exaggeration - skirt;
    let position = input.tile_offset + (local + up * lift);
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.texel = texel_of(input.index);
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

struct TerrainShading {
    direct: f32,
    open: f32,
}

fn terrain_shading(normal: vec3<f32>, up: vec3<f32>, gain: f32) -> TerrainShading {
    let relief = slope_contrast(normal, up, globals.relief_light, gain);
    if globals.uses_real_sun < 0.5 {
        return TerrainShading(relief, relief);
    }
    let direct = max(1.0 + gain * (dot(normal, globals.sun_direction) - dot(up, globals.sun_direction)), 0.0);
    return TerrainShading(min(0.72 * direct + 0.28 * relief, 2.0), mix(1.0, relief, 0.28));
}

fn terrain_light(up: vec3<f32>, shading: TerrainShading, visible: f32) -> vec3<f32> {
    let direct = sun_light(up, up) * shading.direct * visible;
    return (direct + sky_light(up, up) * shading.open) * PER_PI;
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
    let water = water_at(input.texel);
    let ripples = ocean_place(input.view_position);
    let ripples_dx = dpdx(ripples);
    let ripples_dy = dpdy(ripples);
    let sand = textureSample(cover_texture, surface_sampler, cell_fraction(input.texel));
    let ground = ground_surface(input.view_position);
    if is_tidal_water(water, height) {
        discard;
    }
    let is_land = water.y < 0.25;
    let is_seabed = height < 0.0 && !is_land;
    let frozen = snow_and_sea_ice(up);
    let sea_ice = select(0.0, frozen.y, is_seabed);
    let normal = normalize(up - gradient * globals.exaggeration * (1.0 - sea_ice));
    let metres_per_pixel = distance / globals.pixels_per_radian;
    let gain = clamp(1.3 * pow(max(metres_per_pixel, 1.0) / 60.0, 0.45), 1.3, 9.0);
    var tint = land_tint(height);
    if is_seabed {
        tint = ocean_tint(-height);
    } else if height < 0.0 {
        tint = land_tint(0.0);
    }
    if is_seabed {
        let depth = max(globals.sea_level - height * globals.exaggeration, 0.0);
        let through = SEABED_SAND * exp(-depth * WATER_ABSORPTION_PER_M);
        tint = mix(tint, through, (1.0 - smoothstep(4.0, 14.0, depth)) * globals.sea);
        tint = mix(tint, SEA_ICE_COLOR, sea_ice);
    } else {
        tint = mix(mix(tint * (1.0 - sand.a) + sand.rgb, ground.rgb, ground.a), SNOW_COLOR, frozen.x);
    }
    if input.has_relief < 0.5 {
        tint = vec3<f32>(0.22, 0.24, 0.27);
    }

    let shading = terrain_shading(normal, up, gain);
    let low = smoothstep(-6.0, -3.0, height) * (1.0 - frozen.y);
    let near_sea = textureSampleLevel(water_texture, surface_sampler, cell_fraction(input.texel), 4.0).g;
    let beach = low * globals.sea * (1.0 - smoothstep(1.0, 1.9, height));
    if near_sea > 0.0 && beach > 0.0 {
        tint = mix(tint, WET_SAND, smoothstep(0.42, 0.62, coast_mask(input.texel)) * beach);
    }
    let painted = smoothstep(0.8, 0.95, water.y)
        * (1.0 - smoothstep(0.3, 0.8, height))
        * low
        * (1.0 - globals.sea);
    let wet = max(smoothstep(0.15, 0.65, water.x), painted);
    let visible = sun_visibility(input.view_position, normal);
    var color = tint * terrain_light(up, shading, visible);
    if wet > 0.0 {
        let body = mix(RIVER_COLOR, SHALLOW_SEA_COLOR, painted);
        let mirror = inland_mirror(body, up, input.view_position, ripples_dx, ripples_dy, mix(visible, 1.0, SHADOW_LOST_ON_WATER));
        color = mix(color, mirror.color, wet);
    }
    return vec4<f32>(finish(color, input.view_position), 1.0);
}
