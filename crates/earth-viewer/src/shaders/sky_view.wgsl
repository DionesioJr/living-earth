@group(0) @binding(6) var sky_view_lut: texture_2d_array<f32>;
@group(0) @binding(7) var sky_view_sampler: sampler;

const CLEAR_DAY_GAIN: f32 = 1.45;

fn sky_azimuth_cosine(ray: vec3<f32>, light: vec3<f32>) -> f32 {
    let up = globals.local_up;
    let level_ray = ray - up * dot(ray, up);
    let level_light = light - up * dot(light, up);
    let lengths = length(level_ray) * length(level_light);
    if lengths < 1.0e-5 {
        return 1.0;
    }
    return dot(level_ray, level_light) / lengths;
}

fn sky_radiance(ray: vec3<f32>) -> vec3<f32> {
    let radius = globals.view_radius;
    let horizon = cos(AIR_PI - air_horizon_angle(radius));
    let zenith_cosine = max(dot(ray, globals.local_up), horizon + 0.002);
    let sun_uv = air_sky_uv(radius, zenith_cosine, sky_azimuth_cosine(ray, globals.sky_sun));
    var radiance = textureSampleLevel(sky_view_lut, sky_view_sampler, sun_uv, 0, 0.0).rgb;
    if globals.moon_strength > 0.0 {
        let moon_uv = air_sky_uv(radius, zenith_cosine, sky_azimuth_cosine(ray, globals.moon_direction));
        radiance += textureSampleLevel(sky_view_lut, sky_view_sampler, moon_uv, 1, 0.0).rgb * AIR_MOON_TINT * globals.moon_strength;
    }
    let sun_cosine = dot(globals.sky_sun, globals.local_up);
    let lit = mix(1.0, CLEAR_DAY_GAIN, smoothstep(0.1, 0.45, sun_cosine));
    return radiance * lit + air_night(zenith_cosine, sun_cosine);
}

const GROUND_HAZE_PER_KM: f32 = 0.06;
const GROUND_HAZE_HEIGHT_M: f32 = 800.0;
const EARTH_MEAN_RADIUS_M: f32 = 6371000.0;

fn mean_density(low: f32, high: f32, scale: f32) -> f32 {
    let base = max(low, 0.0) / scale;
    let rise = max(high, 0.0) / scale - base;
    if abs(rise) < 0.01 {
        return exp(-base - 0.5 * rise);
    }
    return (exp(-base) - exp(-base - rise)) / rise;
}

fn haze_through(position: vec3<f32>) -> vec3<f32> {
    let distance = length(position);
    if globals.physical_sky < 0.5 {
        return exp(-distance * globals.air_extinction);
    }
    let climb = dot(position, globals.local_up);
    let height = globals.eye_height + climb + max(distance * distance - climb * climb, 0.0) / (2.0 * EARTH_MEAN_RADIUS_M);
    let thick = AIR_RAYLEIGH * mean_density(globals.eye_height, height, 8000.0)
        + vec3<f32>(AIR_MIE_EXTINCTION * mean_density(globals.eye_height, height, 1200.0))
        + vec3<f32>(GROUND_HAZE_PER_KM * mean_density(globals.eye_height, height, GROUND_HAZE_HEIGHT_M));
    return exp(-thick * (distance * 0.001 * globals.clear_air));
}

fn haze_radiance(position: vec3<f32>) -> vec3<f32> {
    if globals.physical_sky < 0.5 {
        return globals.haze_color;
    }
    let ray = normalize(position);
    let level = ray - globals.local_up * dot(ray, globals.local_up);
    let radiance = sky_radiance(level / max(length(level), 1.0e-4));
    let grey = dot(radiance, vec3<f32>(0.2126, 0.7152, 0.0722));
    return mix(radiance, vec3<f32>(grey), globals.overcast * 0.7);
}

fn finish(radiance: vec3<f32>, position: vec3<f32>) -> vec3<f32> {
    return tone(mix(haze_radiance(position), radiance, haze_through(position)));
}
