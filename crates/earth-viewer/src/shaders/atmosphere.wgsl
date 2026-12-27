const AIR_PI: f32 = 3.14159265;
const AIR_BOTTOM_KM: f32 = 6360.0;
const AIR_TOP_KM: f32 = 6460.0;
const AIR_RAYLEIGH: vec3<f32> = vec3<f32>(0.005802, 0.013558, 0.033100);
const AIR_MIE_SCATTERING: f32 = 0.003996;
const AIR_MIE_EXTINCTION: f32 = 0.004440;
const AIR_OZONE: vec3<f32> = vec3<f32>(0.000650, 0.001881, 0.000085);
const AIR_MIE_G: f32 = 0.8;
const AIR_SKY_SIZE: vec2<f32> = vec2<f32>(192.0, 108.0);
const AIR_MULTIPLE_SIZE: f32 = 32.0;
const AIR_MOON_TINT: vec3<f32> = vec3<f32>(1.0, 0.96, 0.92);
const AIR_NIGHT_HORIZON: vec3<f32> = vec3<f32>(0.000027, 0.000029, 0.000040);
const AIR_NIGHT_ZENITH: vec3<f32> = vec3<f32>(0.000005, 0.000009, 0.000020);

struct AirMedium {
    rayleigh: vec3<f32>,
    mie: f32,
    extinction: vec3<f32>,
}

fn air_medium(height: f32) -> AirMedium {
    let rayleigh = AIR_RAYLEIGH * exp(-max(height, 0.0) / 8.0);
    let mie_density = exp(-max(height, 0.0) / 1.2);
    let ozone = max(1.0 - abs(height - 25.0) / 15.0, 0.0);
    return AirMedium(
        rayleigh,
        AIR_MIE_SCATTERING * mie_density,
        rayleigh + vec3<f32>(AIR_MIE_EXTINCTION * mie_density) + AIR_OZONE * ozone,
    );
}

fn air_sphere(origin: vec3<f32>, direction: vec3<f32>, radius: f32) -> vec2<f32> {
    let along = dot(origin, direction);
    let miss = origin - direction * along;
    let inside = radius * radius - dot(miss, miss);
    if inside < 0.0 {
        return vec2<f32>(1.0, -1.0);
    }
    let half_chord = sqrt(inside);
    return vec2<f32>(-along - half_chord, -along + half_chord);
}

fn air_rayleigh_phase(cosine: f32) -> f32 {
    return 3.0 / (16.0 * AIR_PI) * (1.0 + cosine * cosine);
}

fn air_mie_phase(cosine: f32) -> f32 {
    let g = AIR_MIE_G;
    let scale = 3.0 / (8.0 * AIR_PI) * (1.0 - g * g) / (2.0 + g * g);
    return scale * (1.0 + cosine * cosine) / pow(1.0 + g * g - 2.0 * g * cosine, 1.5);
}

fn air_unit_to_texel(value: f32, size: f32) -> f32 {
    return (value + 0.5 / size) * (size / (size + 1.0));
}

fn air_texel_to_unit(value: f32, size: f32) -> f32 {
    return (value - 0.5 / size) * (size / (size - 1.0));
}

fn air_transmittance_uv(radius: f32, cosine: f32) -> vec2<f32> {
    let horizon = sqrt(AIR_TOP_KM * AIR_TOP_KM - AIR_BOTTOM_KM * AIR_BOTTOM_KM);
    let rho = sqrt(max(radius * radius - AIR_BOTTOM_KM * AIR_BOTTOM_KM, 0.0));
    let discriminant = radius * radius * (cosine * cosine - 1.0) + AIR_TOP_KM * AIR_TOP_KM;
    let distance = max(-radius * cosine + sqrt(max(discriminant, 0.0)), 0.0);
    let nearest = AIR_TOP_KM - radius;
    let farthest = rho + horizon;
    return vec2<f32>((distance - nearest) / (farthest - nearest), rho / horizon);
}

fn air_multiple_uv(radius: f32, sun_cosine: f32) -> vec2<f32> {
    let uv = saturate(vec2<f32>(
        sun_cosine * 0.5 + 0.5,
        (radius - AIR_BOTTOM_KM) / (AIR_TOP_KM - AIR_BOTTOM_KM),
    ));
    return vec2<f32>(air_unit_to_texel(uv.x, AIR_MULTIPLE_SIZE), air_unit_to_texel(uv.y, AIR_MULTIPLE_SIZE));
}

fn air_horizon_angle(radius: f32) -> f32 {
    return acos(sqrt(max(radius * radius - AIR_BOTTOM_KM * AIR_BOTTOM_KM, 0.0)) / radius);
}

fn air_sky_uv(radius: f32, zenith_cosine: f32, light_view_cosine: f32) -> vec2<f32> {
    let below = air_horizon_angle(radius);
    let above = AIR_PI - below;
    let angle = acos(clamp(zenith_cosine, -1.0, 1.0));
    var v: f32;
    if angle <= above {
        v = 0.5 * (1.0 - sqrt(max(1.0 - angle / above, 0.0)));
    } else {
        v = 0.5 + 0.5 * sqrt(max((angle - above) / below, 0.0));
    }
    let u = sqrt(saturate(0.5 - 0.5 * light_view_cosine));
    return vec2<f32>(air_unit_to_texel(u, AIR_SKY_SIZE.x), air_unit_to_texel(v, AIR_SKY_SIZE.y));
}

fn air_tone(radiance: vec3<f32>, exposure: f32) -> vec3<f32> {
    return vec3<f32>(1.0) - exp(-radiance * exposure);
}

fn air_night(zenith_cosine: f32, sun_cosine: f32) -> vec3<f32> {
    let night = 1.0 - smoothstep(-0.20, -0.02, sun_cosine);
    let height = sqrt(saturate(zenith_cosine));
    return mix(AIR_NIGHT_HORIZON, AIR_NIGHT_ZENITH, height) * night;
}
