const SURFACE_BIAS_PIXELS: f32 = 1.5;
const WAVES_STOP_AT_ICE: f32 = 0.9;
const WATER_F0: f32 = 0.02;
const SCATTER_PER_M: f32 = 0.33;
const FOAM_COLOR: vec3<f32> = vec3<f32>(0.62, 0.66, 0.68);
const PI: f32 = 3.14159265;

struct Ocean {
    east_wind: vec4<f32>,
    north_height: vec4<f32>,
    tiles: array<vec4<f32>, 3>,
    foam: vec4<f32>,
    motion: vec4<f32>,
}

@group(2) @binding(0) var<uniform> ocean: Ocean;
@group(2) @binding(1) var ocean_maps: texture_2d_array<f32>;
@group(2) @binding(2) var ocean_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) texel: vec2<f32>,
    @location(1) up: vec3<f32>,
    @location(2) view_position: vec3<f32>,
}

struct Surface {
    slope: vec2<f32>,
    variance: f32,
    folding: f32,
    grain: f32,
    swirl: f32,
    patches: f32,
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

fn surface_of(view_position: vec3<f32>) -> Surface {
    let place = vec2<f32>(dot(view_position, ocean.east_wind.xyz), dot(view_position, ocean.north_height.xyz));
    let first = ocean.tiles[0].xy + place / max(ocean.tiles[0].z, 1.0);
    let turned = vec2<f32>(0.8 * first.x - 0.6 * first.y, 0.6 * first.x + 0.8 * first.y) * 0.137;
    let gust = textureSample(ocean_maps, ocean_sampler, turned, 0).z;
    let usual = textureSampleLevel(ocean_maps, ocean_sampler, turned, 0, 7.0).z;
    var surface: Surface;
    surface.patches = clamp(sqrt(gust / max(usual, 0.000001)), 0.0, 2.0);
    let strength = mix(1.0, clamp(surface.patches, 0.55, 1.45), 0.6) * ocean.foam.w;
    surface.folding = 1.0;
    for (var index = 0; index < 3; index += 1) {
        let tile = ocean.tiles[index];
        let at = tile.xy + place / max(tile.z, 1.0);
        let map = textureSample(ocean_maps, ocean_sampler, at, index);
        let used = tile.w * ocean.foam.w;
        surface.slope += map.xy * strength * used;
        surface.variance += max(map.z - dot(map.xy, map.xy), 0.0) * strength * strength * used;
        surface.folding += (map.w - 1.0) * used;
        if index == 1 {
            surface.swirl = clamp(length(map.xy) * 6.0, 0.0, 1.0) * used;
        }
        if index == 2 {
            surface.grain = clamp(length(map.xy) * 4.0, 0.0, 1.0) * used;
        }
    }
    let cox_munk = 0.003 + 0.00512 * ocean.east_wind.w;
    surface.variance += mix(0.02, 0.25 * cox_munk + 0.001, ocean.foam.w);
    return surface;
}

fn wave_normal(up: vec3<f32>, slope: vec2<f32>) -> vec3<f32> {
    let east = ocean.east_wind.xyz - up * dot(up, ocean.east_wind.xyz);
    let north = ocean.north_height.xyz - up * dot(up, ocean.north_height.xyz);
    return normalize(up - east * slope.x - north * slope.y);
}

fn reflected_sky(ray: vec3<f32>, up: vec3<f32>, roughness: f32) -> vec3<f32> {
    let elevation = clamp(max(dot(ray, up), 0.6 * roughness), 0.0, 1.0);
    let low = pow(1.0 - elevation, 5.0);
    if globals.uses_real_sun < 0.5 {
        return mix(vec3<f32>(0.06, 0.19, 0.50), globals.haze_color, low);
    }
    let sun_elevation = dot(up, globals.sun_direction);
    let daylight = smoothstep(-0.14, 0.16, sun_elevation);
    let zenith = vec3<f32>(0.06, 0.19, 0.50) * mix(0.012, 1.0, daylight);
    let horizon = mix(vec3<f32>(0.010, 0.018, 0.045), vec3<f32>(0.38, 0.52, 0.74), daylight);
    let toward_sun = 0.5 + 0.5 * dot(ray, globals.sun_direction);
    let dusk = smoothstep(-0.24, -0.02, sun_elevation) * (1.0 - smoothstep(0.05, 0.35, sun_elevation));
    let glow = (vec3<f32>(0.62, 0.17, 0.035) * exp(-elevation * 9.0)
        + vec3<f32>(0.42, 0.24, 0.07) * exp(-elevation * 3.5) * toward_sun) * dusk * pow(toward_sun, 4.0);
    return mix(zenith, horizon, low) + glow;
}

fn glitter(normal: vec3<f32>, view: vec3<f32>, light: vec3<f32>, variance: f32) -> f32 {
    let half_way = normalize(view + light);
    let aligned = max(dot(normal, half_way), 0.05);
    let tilt = (1.0 - aligned * aligned) / (aligned * aligned);
    let share = exp(-tilt / variance) / (PI * variance * aligned * aligned * aligned * aligned);
    let fresnel = WATER_F0 + (1.0 - WATER_F0) * pow(1.0 - max(dot(view, half_way), 0.0), 5.0);
    return share * fresnel / (4.0 * max(dot(normal, view), 0.25));
}

fn shore_foam(depth: f32, surface: Surface) -> f32 {
    let height = ocean.north_height.w;
    let band = clamp(0.3 + 0.6 * height, 0.35, 1.6);
    let reach = depth + ((surface.patches - 1.0) * 0.25 + (surface.grain - 0.4) * 0.35) * band;
    let wash = 1.0 - smoothstep(0.0, 0.45 * band, reach);
    let phase = reach / band * 7.0 + ocean.motion.x * 1.2 + surface.patches * 2.0 + surface.swirl * 5.0;
    let breakers = smoothstep(0.55, 1.0, sin(phase)) * (1.0 - smoothstep(0.5 * band, 1.8 * band, reach));
    let strength = clamp(height / 0.6, 0.25, 1.0);
    let breakup = (0.3 + 0.9 * surface.grain) * (0.35 + 0.9 * surface.swirl);
    return clamp((wash + breakers * 0.45) * breakup * strength * 1.3, 0.0, 1.0);
}

fn light_on_water(up: vec3<f32>) -> vec3<f32> {
    if globals.uses_real_sun < 0.5 {
        return vec3<f32>(0.9);
    }
    let elevation = dot(up, globals.sun_direction);
    let moon_up = smoothstep(-0.05, 0.15, dot(up, globals.moon_direction)) * globals.moon_light;
    let night = NIGHT_LIGHT * 0.5 + MOON_COLOR * moon_up * 0.06;
    return mix(night, sunlight(elevation) * 0.85, day_amount(elevation));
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
    let terrain = textureSample(surface_texture, surface_sampler, input.texel);
    let coast = coast_mask(input.texel);
    let water = water_at(input.texel);
    let up = normalize(input.up);
    let ice = snow_and_sea_ice(up).y;
    var surface = surface_of(input.view_position);
    let depth = globals.sea_level - terrain.z * globals.exaggeration;
    let sea = smoothstep(0.25, 0.6, water.y);
    if depth <= 0.0 || sea <= 0.0 {
        discard;
    }
    let distance = length(input.view_position);
    let view = -input.view_position / max(distance, 0.001);
    let calm = 1.0 - step(WAVES_STOP_AT_ICE, ice);
    let normal = wave_normal(up, surface.slope * calm);
    let facing = max(dot(normal, view), max(dot(up, view), 0.02) * 0.5);
    let spread = sqrt(surface.variance);
    let fresnel = WATER_F0 + (1.0 - WATER_F0)
        * pow(1.0 - facing, 5.0 * exp(-2.69 * spread)) / (1.0 + 22.7 * pow(spread, 1.5));

    let shelf = mix(SHALLOW_SEA_COLOR, vec3<f32>(0.012, 0.095, 0.19), smoothstep(2.0, 60.0, depth));
    let body = mix(shelf, vec3<f32>(0.006, 0.035, 0.11), smoothstep(100.0, 2500.0, depth));
    let lit_body = body * light_on_water(up) * (0.9 + 0.5 * dot(surface.slope, surface.slope));
    let cover = 1.0 - exp(-depth * SCATTER_PER_M / max(dot(up, view), 0.3));
    let ray = reflect(-view, normal);
    var color = fresnel * reflected_sky(ray, up, spread) + (1.0 - fresnel) * cover * lit_body;
    var alpha = fresnel + (1.0 - fresnel) * cover;

    if globals.uses_real_sun > 0.5 {
        let sun_elevation = dot(up, globals.sun_direction);
        let warmth = mix(vec3<f32>(1.0, 0.55, 0.25), vec3<f32>(1.0, 0.93, 0.82), smoothstep(0.0, 0.30, sun_elevation));
        let sun = glitter(normal, view, globals.sun_direction, surface.variance)
            * smoothstep(-0.02, 0.05, sun_elevation);
        let moon = glitter(normal, view, globals.moon_direction, surface.variance)
            * smoothstep(-0.02, 0.10, dot(up, globals.moon_direction))
            * pow(globals.moon_light, 3.0) * (1.0 - day_amount(sun_elevation));
        color += warmth * min(sun * 1.5, 1.8) + MOON_COLOR * min(moon * 0.28, 0.55);
    }

    let crest = clamp((ocean.foam.x - surface.folding) / (0.7 * ocean.foam.y), 0.0, 1.0);
    let windy = smoothstep(3.5, 6.0, ocean.east_wind.w);
    let close = 1.0 - smoothstep(1500.0, 8000.0, distance);
    let whitecaps = mix(ocean.foam.z, crest * (0.35 + 0.9 * surface.grain), close) * windy;
    let foam = clamp(max(whitecaps, shore_foam(depth * smoothstep(0.66, 0.82, coast), surface)), 0.0, 1.0)
        * ocean.foam.w * calm * 0.9;
    color = mix(color, FOAM_COLOR * light_on_water(up), foam);
    alpha = mix(alpha, 1.0, foam);

    color = mix(color, sea_ice_light(up) * alpha, ice);
    alpha = mix(alpha, 1.0, ice);
    let hazed = with_haze(color / max(alpha, 0.001), distance) * alpha;
    let shore = max(smoothstep(0.62, 0.74, coast), smoothstep(3.8, 6.0, depth));
    let edge = smoothstep(0.0, 0.12, depth) * shore * sea * globals.sea;
    return vec4<f32>(hazed * edge, alpha * edge);
}
