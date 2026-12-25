struct LutParams {
    radius: f32,
    sun_cosine: f32,
    moon_cosine: f32,
    exposure: f32,
    forward_sun: f32,
    forward_moon: f32,
    moon_strength: f32,
    padding: f32,
}

@group(0) @binding(0) var<uniform> params: LutParams;
@group(0) @binding(1) var lut_sampler: sampler;
@group(0) @binding(2) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(3) var multiple_lut: texture_2d<f32>;
@group(0) @binding(4) var sky_lut: texture_2d_array<f32>;
@group(0) @binding(5) var transmittance_target: texture_storage_2d<rgba16float, write>;
@group(0) @binding(6) var multiple_target: texture_storage_2d<rgba16float, write>;
@group(0) @binding(7) var sky_target: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(8) var<storage, read_write> haze: vec4<f32>;

const TRANSMITTANCE_STEPS: u32 = 40u;
const MULTIPLE_STEPS: u32 = 20u;
const MULTIPLE_DIRECTIONS: u32 = 64u;
const SKY_STEPS: u32 = 30u;
const GROUND_ALBEDO: f32 = 0.2;

fn sun_transmittance(radius: f32, cosine: f32) -> vec3<f32> {
    let horizon = -sqrt(max(1.0 - AIR_BOTTOM_KM * AIR_BOTTOM_KM / (radius * radius), 0.0));
    let lit = smoothstep(horizon - 0.005, horizon + 0.005, cosine);
    return lit * textureSampleLevel(transmittance_lut, lut_sampler, air_transmittance_uv(radius, cosine), 0.0).rgb;
}

fn path_end(origin: vec3<f32>, direction: vec3<f32>) -> vec2<f32> {
    let ground = air_sphere(origin, direction, AIR_BOTTOM_KM);
    if ground.x <= ground.y && ground.x > 0.0 {
        return vec2<f32>(ground.x, 1.0);
    }
    return vec2<f32>(max(air_sphere(origin, direction, AIR_TOP_KM).y, 0.0), 0.0);
}

@compute @workgroup_size(8, 8)
fn transmittance_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(textureDimensions(transmittance_target));
    let horizon_sq = AIR_TOP_KM * AIR_TOP_KM - AIR_BOTTOM_KM * AIR_BOTTOM_KM;
    let rho = sqrt(horizon_sq) * uv.y;
    let radius = sqrt(rho * rho + AIR_BOTTOM_KM * AIR_BOTTOM_KM);
    let nearest = AIR_TOP_KM - radius;
    let distance = nearest + uv.x * (rho + sqrt(horizon_sq) - nearest);
    var cosine = 1.0;
    if distance > 0.0 {
        cosine = clamp((horizon_sq - rho * rho - distance * distance) / (2.0 * radius * distance), -1.0, 1.0);
    }
    let origin = vec3<f32>(0.0, 0.0, radius);
    let direction = vec3<f32>(sqrt(max(1.0 - cosine * cosine, 0.0)), 0.0, cosine);
    let step = distance / f32(TRANSMITTANCE_STEPS);
    var depth = vec3<f32>(0.0);
    for (var index = 0u; index < TRANSMITTANCE_STEPS; index += 1u) {
        let point = origin + direction * ((f32(index) + 0.5) * step);
        depth += air_medium(length(point) - AIR_BOTTOM_KM).extinction * step;
    }
    textureStore(transmittance_target, id.xy, vec4<f32>(exp(-depth), 1.0));
}

@compute @workgroup_size(8, 8)
fn multiple_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let pixel = (vec2<f32>(id.xy) + 0.5) / AIR_MULTIPLE_SIZE;
    let uv = vec2<f32>(air_texel_to_unit(pixel.x, AIR_MULTIPLE_SIZE), air_texel_to_unit(pixel.y, AIR_MULTIPLE_SIZE));
    let sun_cosine = uv.x * 2.0 - 1.0;
    let sun = vec3<f32>(0.0, sqrt(saturate(1.0 - sun_cosine * sun_cosine)), sun_cosine);
    let radius = AIR_BOTTOM_KM + 0.01 + saturate(uv.y) * (AIR_TOP_KM - AIR_BOTTOM_KM - 0.02);
    let origin = vec3<f32>(0.0, 0.0, radius);
    var second = vec3<f32>(0.0);
    var transfer = vec3<f32>(0.0);
    for (var ray = 0u; ray < MULTIPLE_DIRECTIONS; ray += 1u) {
        let turn = 2.0 * AIR_PI * f32(ray) / 1.6180339887;
        let height = 1.0 - 2.0 * (f32(ray) + 0.5) / f32(MULTIPLE_DIRECTIONS);
        let level = sqrt(max(1.0 - height * height, 0.0));
        let direction = vec3<f32>(cos(turn) * level, sin(turn) * level, height);
        let end = path_end(origin, direction);
        let step = end.x / f32(MULTIPLE_STEPS);
        var through = vec3<f32>(1.0);
        for (var index = 0u; index < MULTIPLE_STEPS; index += 1u) {
            let point = origin + direction * ((f32(index) + 0.3) * step);
            let height_km = length(point) - AIR_BOTTOM_KM;
            let medium = air_medium(height_km);
            let kept = exp(-medium.extinction * step);
            let scattering = medium.rayleigh + vec3<f32>(medium.mie);
            let gathered = through * (1.0 - kept) * scattering / medium.extinction;
            let light = sun_transmittance(length(point), dot(normalize(point), sun));
            second += gathered * light / (4.0 * AIR_PI);
            transfer += gathered;
            through *= kept;
        }
        if end.y > 0.5 {
            let up = normalize(origin + direction * end.x);
            let cosine = dot(up, sun);
            second += through * sun_transmittance(AIR_BOTTOM_KM + 0.01, cosine) * saturate(cosine) * GROUND_ALBEDO / AIR_PI;
        }
    }
    let count = f32(MULTIPLE_DIRECTIONS);
    let total = second / count / (1.0 - transfer / count);
    textureStore(multiple_target, id.xy, vec4<f32>(total, 1.0));
}

@compute @workgroup_size(8, 8)
fn sky_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if f32(id.x) >= AIR_SKY_SIZE.x || f32(id.y) >= AIR_SKY_SIZE.y {
        return;
    }
    let pixel = (vec2<f32>(id.xy) + 0.5) / AIR_SKY_SIZE;
    let uv = vec2<f32>(air_texel_to_unit(pixel.x, AIR_SKY_SIZE.x), air_texel_to_unit(pixel.y, AIR_SKY_SIZE.y));
    let radius = params.radius;
    let below = air_horizon_angle(radius);
    let above = AIR_PI - below;
    var angle: f32;
    if uv.y < 0.5 {
        let coordinate = 1.0 - 2.0 * uv.y;
        angle = above * (1.0 - coordinate * coordinate);
    } else {
        let coordinate = 2.0 * uv.y - 1.0;
        angle = above + below * coordinate * coordinate;
    }
    let toward = 1.0 - 2.0 * uv.x * uv.x;
    let direction = vec3<f32>(
        sin(angle) * toward,
        sin(angle) * sqrt(max(1.0 - toward * toward, 0.0)),
        cos(angle),
    );
    let light_cosine = select(params.sun_cosine, params.moon_cosine, id.z == 1u);
    let light = vec3<f32>(sqrt(max(1.0 - light_cosine * light_cosine, 0.0)), 0.0, light_cosine);
    var origin = vec3<f32>(0.0, 0.0, radius);
    let top = air_sphere(origin, direction, AIR_TOP_KM);
    if radius > AIR_TOP_KM {
        if top.x > top.y || top.x < 0.0 {
            textureStore(sky_target, id.xy, id.z, vec4<f32>(0.0));
            return;
        }
        origin += direction * (top.x + 0.001);
    }
    let length_km = path_end(origin, direction).x;
    let cosine = dot(direction, light);
    let rayleigh = air_rayleigh_phase(cosine);
    let mie = air_mie_phase(cosine);
    var through = vec3<f32>(1.0);
    var radiance = vec3<f32>(0.0);
    var start = 0.0;
    for (var index = 0u; index < SKY_STEPS; index += 1u) {
        let fraction = f32(index + 1u) / f32(SKY_STEPS);
        let finish = length_km * fraction * fraction;
        let step = finish - start;
        let point = origin + direction * (start + 0.3 * step);
        start = finish;
        let point_radius = length(point);
        let medium = air_medium(point_radius - AIR_BOTTOM_KM);
        let light_here = dot(point / point_radius, light);
        let multiple = textureSampleLevel(multiple_lut, lut_sampler, air_multiple_uv(point_radius, light_here), 0.0).rgb;
        let source = sun_transmittance(point_radius, light_here) * (medium.rayleigh * rayleigh + vec3<f32>(medium.mie * mie))
            + multiple * (medium.rayleigh + vec3<f32>(medium.mie));
        let kept = exp(-medium.extinction * step);
        radiance += through * source * (1.0 - kept) / medium.extinction;
        through *= kept;
    }
    textureStore(sky_target, id.xy, id.z, vec4<f32>(radiance, 1.0));
}

@compute @workgroup_size(1)
fn haze_main() {
    let above = AIR_PI - air_horizon_angle(params.radius);
    let zenith_cosine = cos(min(above, AIR_PI * 0.5 - 0.045));
    let turns = array<f32, 3>(-1.3, 0.0, 1.3);
    var radiance = vec3<f32>(0.0);
    for (var index = 0u; index < 3u; index += 1u) {
        let sun_angle = acos(clamp(params.forward_sun, -1.0, 1.0)) + turns[index];
        let moon_angle = acos(clamp(params.forward_moon, -1.0, 1.0)) + turns[index];
        let sun_uv = air_sky_uv(params.radius, zenith_cosine, cos(sun_angle));
        let moon_uv = air_sky_uv(params.radius, zenith_cosine, cos(moon_angle));
        radiance += textureSampleLevel(sky_lut, lut_sampler, sun_uv, 0, 0.0).rgb;
        radiance += textureSampleLevel(sky_lut, lut_sampler, moon_uv, 1, 0.0).rgb * AIR_MOON_TINT * params.moon_strength;
    }
    let color = air_tone(radiance / 3.0, params.exposure) + air_night(zenith_cosine, params.sun_cosine);
    haze = vec4<f32>(color, 1.0);
}
