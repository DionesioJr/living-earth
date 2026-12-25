const WATER_F0: f32 = 0.02;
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

struct Surface {
    slope: vec2<f32>,
    variance: f32,
    folding: f32,
    grain: f32,
    swirl: f32,
    patches: f32,
}

fn ocean_place(view_position: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(dot(view_position, ocean.east_wind.xyz), dot(view_position, ocean.north_height.xyz));
}

fn gust_place(first: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(0.8 * first.x - 0.6 * first.y, 0.6 * first.x + 0.8 * first.y) * 0.137;
}

fn surface_of(place: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, longest: i32) -> Surface {
    let widest = max(ocean.tiles[0].z, 1.0);
    let turned = gust_place(ocean.tiles[0].xy + place / widest);
    let gust = textureSampleGrad(ocean_maps, ocean_sampler, turned, 0, gust_place(dx / widest), gust_place(dy / widest)).z;
    let usual = textureSampleLevel(ocean_maps, ocean_sampler, turned, 0, 7.0).z;
    var surface: Surface;
    surface.patches = clamp(sqrt(gust / max(usual, 0.000001)), 0.0, 2.0);
    let strength = mix(1.0, clamp(surface.patches, 0.55, 1.45), 0.6) * ocean.foam.w;
    surface.folding = 1.0;
    for (var index = longest; index < 3; index += 1) {
        let tile = ocean.tiles[index];
        let size = max(tile.z, 1.0);
        let map = textureSampleGrad(ocean_maps, ocean_sampler, tile.xy + place / size, index, dx / size, dy / size);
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

fn light_on_water(up: vec3<f32>) -> vec3<f32> {
    if globals.uses_real_sun < 0.5 {
        return vec3<f32>(0.9);
    }
    let elevation = dot(up, globals.sun_direction);
    let moon_up = smoothstep(-0.05, 0.15, dot(up, globals.moon_direction)) * globals.moon_light;
    let night = NIGHT_LIGHT * 0.5 + MOON_COLOR * moon_up * 0.06;
    return mix(night, sunlight(elevation) * 0.85, day_amount(elevation));
}
