struct Region {
    east: vec4<f32>,
    north: vec4<f32>,
    colors: vec4<f32>,
    reef: vec4<f32>,
    origin: vec4<f32>,
}

@group(2) @binding(3) var<uniform> region: Region;
@group(2) @binding(4) var water_colors: texture_2d<f32>;
@group(2) @binding(5) var reef_map: texture_2d<f32>;
@group(2) @binding(6) var region_sampler: sampler;

const BODY_GAIN: vec3<f32> = vec3<f32>(2.1, 1.85, 1.4);
const COLOR_FULL_SCALE: f32 = 0.25;
const REGION_EDGE: f32 = 0.04;
const REEF_FARTHEST_M: f32 = 127.5;
const EARTH_RADIUS_M: f32 = 6371000.0;

struct RegionWater {
    body: vec3<f32>,
    known: f32,
    exposure: f32,
    turbidity: f32,
}

fn region_metres(view_position: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(dot(view_position, region.east.xyz), dot(view_position, region.north.xyz));
}

fn region_uv(view_position: vec3<f32>, frame: vec4<f32>) -> vec2<f32> {
    let metres = region_metres(view_position);
    return vec2<f32>(frame.x + metres.x * frame.z, frame.y - metres.y * frame.w);
}

fn inside_of(uv: vec2<f32>) -> f32 {
    let edge = min(uv, vec2<f32>(1.0) - uv);
    return smoothstep(0.0, REGION_EDGE, min(edge.x, edge.y));
}

fn region_water(view_position: vec3<f32>) -> RegionWater {
    let uv = region_uv(view_position, region.colors);
    let texel = textureSampleLevel(water_colors, region_sampler, uv, 0.0);
    let reflectance = texel.rgb * texel.rgb * COLOR_FULL_SCALE;
    var water: RegionWater;
    water.known = inside_of(uv) * step(0.000001, region.colors.z);
    water.body = reflectance * BODY_GAIN;
    water.exposure = mix(1.0, texel.a, water.known);
    water.turbidity = smoothstep(0.018, 0.045, reflectance.r) * water.known;
    return water;
}

fn water_body(usual: vec3<f32>, water: RegionWater) -> vec3<f32> {
    return mix(usual, water.body, water.known);
}

fn hashed(cell: vec2<f32>) -> f32 {
    var value = fract(vec3<f32>(cell.xyx) * 0.1031);
    value += dot(value, value.yzx + 33.33);
    return fract((value.x + value.y) * value.z);
}

fn value_noise(place: vec2<f32>) -> f32 {
    let cell = floor(place);
    let part = fract(place);
    let blend = part * part * (3.0 - 2.0 * part);
    let low = mix(hashed(cell), hashed(cell + vec2<f32>(1.0, 0.0)), blend.x);
    let high = mix(hashed(cell + vec2<f32>(0.0, 1.0)), hashed(cell + vec2<f32>(1.0, 1.0)), blend.x);
    return mix(low, high, blend.y);
}

fn lasting_place(view_position: vec3<f32>) -> vec2<f32> {
    return region_metres(view_position) + region.origin.xy;
}

fn is_detailed() -> bool {
    return ocean.foam.w > 0.5;
}

fn wind_patch(view_position: vec3<f32>) -> f32 {
    if !is_detailed() {
        return 0.5;
    }
    let place = lasting_place(view_position);
    let drift = ocean.motion.x * vec2<f32>(0.9, 0.35);
    let broad = value_noise((place - drift) / 83.0);
    let fine = value_noise((place.yx - drift * 1.7) / 19.0);
    return smoothstep(0.28, 0.72, broad * 0.7 + fine * 0.3);
}

fn sea_roughness(view_position: vec3<f32>, water: RegionWater) -> f32 {
    return mix(0.58, 1.0, water.exposure) * mix(0.6, 1.45, wind_patch(view_position));
}

fn warped_place(view_position: vec3<f32>) -> vec2<f32> {
    if !is_detailed() {
        return ocean_place(view_position);
    }
    let place = lasting_place(view_position);
    let warp = vec2<f32>(value_noise(place / 31.0), value_noise(place.yx / 27.0 + 7.3)) - 0.5;
    return ocean_place(view_position) + warp * 5.0;
}

fn reef_distance(view_position: vec3<f32>) -> f32 {
    let uv = region_uv(view_position, region.reef);
    let found = textureSampleLevel(reef_map, region_sampler, uv, 0.0).r * REEF_FARTHEST_M;
    return mix(REEF_FARTHEST_M, found, step(0.001, inside_of(uv)) * step(0.000001, region.reef.z));
}

fn reef_foam(view_position: vec3<f32>, grain: f32) -> f32 {
    let distance = reef_distance(view_position);
    if distance > 60.0 || !is_detailed() {
        return 0.0;
    }
    let place = lasting_place(view_position);
    let time = ocean.motion.x;
    let life = value_noise(place / 26.0 + vec2<f32>(time * 0.09, -time * 0.05));
    let torn = value_noise(place / 3.4 + vec2<f32>(-time * 0.35, time * 0.2));
    let phase = time * 0.8 + value_noise(place / 70.0) * 11.0 - distance * 0.2;
    let surge = smoothstep(0.1, 1.0, sin(phase));
    let line = exp(-distance * distance / 200.0);
    let wash = exp(-distance / 24.0);
    let foam = line * (0.25 + 0.75 * surge) + wash * surge * 0.85;
    let breakup = smoothstep(0.25, 0.85, life * 0.55 + torn * 0.45 + grain * 0.2);
    return clamp(foam * breakup * 2.2, 0.0, 1.0);
}

const SHORT_WAVES: array<vec3<f32>, 4> = array<vec3<f32>, 4>(
    vec3<f32>(1.9, 0.011, 0.0),
    vec3<f32>(2.9, 0.016, 0.7),
    vec3<f32>(4.3, 0.022, -0.55),
    vec3<f32>(6.1, 0.028, 0.3),
);

fn wave_relief(view_position: vec3<f32>, water: RegionWater, radius: f32) -> vec3<f32> {
    if radius <= 0.0 {
        return vec3<f32>(0.0);
    }
    let from_eye = length(region_metres(view_position));
    let near = 1.0 - smoothstep(0.5 * radius, 0.95 * radius, from_eye);
    if near <= 0.0 {
        return vec3<f32>(0.0);
    }
    let amount = near * mix(0.12, 1.0, water.exposure) * mix(0.6, 1.2, wind_patch(view_position));
    var sum = vec3<f32>(0.0);
    for (var index = 0u; index < 8u; index += 1u) {
        let wave = globals.waves[index];
        let phase = dot(wave.xyz, view_position) + wave.w;
        let height = globals.wave_amplitude;
        let turn = -height * sin(phase);
        sum += vec3<f32>(height * cos(phase), turn * dot(wave.xyz, region.east.xyz), turn * dot(wave.xyz, region.north.xyz));
    }
    let toward = normalize(ocean_place_of(globals.waves[3].xyz) + vec2<f32>(0.000001, 0.0));
    let place = lasting_place(view_position);
    let short_near = 1.0 - smoothstep(18.0, 45.0, from_eye);
    var short_waves = SHORT_WAVES;
    for (var index = 0; index < 4; index += 1) {
        let wave = short_waves[index];
        let spin = vec2<f32>(cos(wave.z), sin(wave.z));
        let direction = vec2<f32>(toward.x * spin.x - toward.y * spin.y, toward.x * spin.y + toward.y * spin.x);
        let number = 2.0 * PI / wave.x;
        let wobble = value_noise(place / (wave.x * 2.3)) * 3.0;
        let phase = number * dot(direction, place) - sqrt(9.81 * number) * ocean.motion.x + wobble;
        let swell = mix(1.0, short_near, step(wave.x, 5.0));
        sum += vec3<f32>(cos(phase), -sin(phase) * number * direction) * wave.y * swell;
    }
    return vec3<f32>(sum.x, sum.yz + ripple_slope(place, from_eye) * wind_patch(view_position) * 1.6) * amount
        + vec3<f32>(0.0, ripple_slope(place.yx * 1.31, from_eye) * near * 0.5);
}

fn sun_sparkle(view_position: vec3<f32>) -> f32 {
    if !is_detailed() {
        return 1.0;
    }
    let glint = value_noise(lasting_place(view_position) * 2.6 + ocean.motion.x * vec2<f32>(1.7, -1.3));
    let far = smoothstep(40.0, 260.0, length(view_position));
    return mix(smoothstep(0.38, 0.82, glint) * 1.8, 0.55, far);
}

fn ripple_slope(place: vec2<f32>, from_eye: f32) -> vec2<f32> {
    let fade = 1.0 - smoothstep(20.0, 75.0, from_eye);
    if fade <= 0.0 {
        return vec2<f32>(0.0);
    }
    let at = place / 0.75 + ocean.motion.x * vec2<f32>(0.9, 0.45);
    let step_size = 0.2;
    let here = value_noise(at);
    let slope = vec2<f32>(
        value_noise(at + vec2<f32>(step_size, 0.0)) - here,
        value_noise(at + vec2<f32>(0.0, step_size)) - here,
    ) / step_size;
    return slope * 0.075 * fade;
}

fn ocean_place_of(vector: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(dot(vector, region.east.xyz), dot(vector, region.north.xyz));
}
