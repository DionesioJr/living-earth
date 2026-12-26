struct Clouds {
    eye: vec4<f32>,
    origin: vec4<f32>,
    bounds: vec4<f32>,
    world: vec4<f32>,
    quality: vec4<f32>,
    east: vec4<f32>,
    north: vec4<f32>,
    up: vec4<f32>,
    sun: vec4<f32>,
    offset: vec4<f32>,
    flow: array<vec4<f32>, 3>,
    shift: array<vec4<f32>, 6>,
    frame: vec4<f32>,
    image: vec4<f32>,
}

@group(1) @binding(0) var<uniform> clouds: Clouds;
@group(1) @binding(1) var cover_map: texture_2d_array<f32>;
@group(1) @binding(2) var shape_map: texture_2d_array<f32>;
@group(1) @binding(3) var form_map: texture_2d_array<f32>;
@group(1) @binding(4) var wind_map: texture_2d_array<f32>;
@group(1) @binding(5) var upper_wind_map: texture_2d_array<f32>;
@group(1) @binding(6) var placement_map: texture_2d<f32>;
@group(1) @binding(7) var sheet_map: texture_2d<f32>;
@group(1) @binding(8) var billow_map: texture_3d<f32>;
@group(1) @binding(9) var erosion_map: texture_3d<f32>;
@group(1) @binding(10) var repeat_sampler: sampler;

const TURN: f32 = 6.2831853;
const EARTH_RADIUS: f32 = 6378137.0;
const ROUNDING: vec3<f32> = vec3<f32>(1.0, 1.0, 1.0033641);
const NORMAL_SCALE: vec3<f32> = vec3<f32>(1.0, 1.0, 1.006739497);
const LOW: u32 = 0u;
const MIDDLE: u32 = 1u;
const HIGH: u32 = 2u;
const COARSE: f32 = 3000.0;
const OUTLINE: u32 = 0u;
const SHAPED: u32 = 1u;
const ERODED: u32 = 2u;
const PROBE: u32 = 3u;

var<private> single_phase: i32 = -1;
var<private> cloud_top: f32 = 1.0;

struct Place {
    up: vec3<f32>,
    east: vec3<f32>,
    north: vec3<f32>,
    uv: vec2<f32>,
}

struct Sky {
    cover: vec3<f32>,
    form: vec3<f32>,
    base: vec3<f32>,
    thickness: vec3<f32>,
    darkness: f32,
    wind_low: vec2<f32>,
    wind_middle: vec2<f32>,
    wind_high: vec2<f32>,
}

fn place_of(relative: vec3<f32>) -> Place {
    let position = clouds.eye.xyz / ROUNDING + relative;
    let up = normalize(position * NORMAL_SCALE);
    let level = max(length(up.xy), 1.0e-5);
    let east = vec3<f32>(-up.y, up.x, 0.0) / level;
    let longitude = atan2(up.y, up.x) / TURN + 0.5;
    let latitude = 0.5 - asin(clamp(up.z, -1.0, 1.0)) * 2.0 / TURN;
    let size = vec2<f32>(textureDimensions(cover_map));
    let uv = vec2<f32>(longitude + 0.5 / size.x, (latitude * (size.y - 1.0) + 0.5) / size.y);
    return Place(up, east, cross(up, east), uv);
}

fn at_time(map: texture_2d_array<f32>, uv: vec2<f32>) -> vec4<f32> {
    let before = textureSampleLevel(map, repeat_sampler, uv, 0, 0.0);
    let after = textureSampleLevel(map, repeat_sampler, uv, 1, 0.0);
    return mix(before, after, clouds.origin.w);
}

fn sky_at(place: Place) -> Sky {
    let cover = at_time(cover_map, place.uv);
    let shape = at_time(shape_map, place.uv) * 255.0;
    let form = at_time(form_map, place.uv);
    let wind = at_time(wind_map, place.uv) * 255.0 - 128.0;
    let upper = at_time(upper_wind_map, place.uv);
    let ground = upper.z * 8000.0;
    let lift = ground * (clouds.world.x - 1.0);
    var base = vec3<f32>(shape.x * 16.0, shape.z * 32.0, form.x * 255.0 * 64.0);
    base = max(base, vec3<f32>(ground + 250.0)) + lift;
    return Sky(
        cover.xyz,
        vec3<f32>(cover.w, form.z, form.w),
        base,
        vec3<f32>(shape.y * 64.0, shape.w * 16.0, 1000.0),
        form.y,
        wind.xy,
        wind.zw,
        upper.xy * 255.0 - 128.0,
    );
}

fn quantile_sum(first: f32, second: f32, second_weight: f32) -> f32 {
    let sum = mix(first, second, second_weight);
    let small = max(min(second_weight, 1.0 - second_weight), 0.001);
    let large = 1.0 - small;
    let low = sum * sum / (2.0 * small * large);
    let high = 1.0 - (1.0 - sum) * (1.0 - sum) / (2.0 * small * large);
    let middle = (sum - small * 0.5) / large;
    return select(select(middle, high, sum > large), low, sum < small);
}

fn plane_weights(up: vec3<f32>) -> vec3<f32> {
    var weight = pow(abs(up), vec3<f32>(24.0));
    weight = weight / (weight.x + weight.y + weight.z);
    weight = select(weight, vec3<f32>(0.0), weight < vec3<f32>(0.04));
    return weight / (weight.x + weight.y + weight.z);
}

fn flat_level(footprint: f32, period: f32) -> f32 {
    return log2(max(footprint * f32(textureDimensions(placement_map).x) / period, 1.0));
}

fn flat_noise(point: vec3<f32>, up: vec3<f32>, period: f32, footprint: f32, is_sheet: bool) -> vec4<f32> {
    let weight = plane_weights(up);
    let level = flat_level(footprint, period);
    let planes = array<vec2<f32>, 3>(point.yz, point.xz, point.xy);
    var value = vec4<f32>(0.0);
    for (var axis = 0u; axis < 3u; axis += 1u) {
        if weight[axis] > 0.0 {
            let uv = planes[axis] / period;
            if is_sheet {
                value += weight[axis] * textureSampleLevel(sheet_map, repeat_sampler, uv, level);
            } else {
                value += weight[axis] * textureSampleLevel(placement_map, repeat_sampler, uv, level);
            }
        }
    }
    return value;
}

fn volume_noise(point: vec3<f32>, period: f32, footprint: f32) -> vec4<f32> {
    let level = log2(max(footprint * f32(textureDimensions(billow_map).x) / period, 1.0));
    return textureSampleLevel(billow_map, repeat_sampler, point / period, level);
}

fn drifted(relative: vec3<f32>, place: Place, wind: vec2<f32>, layer: u32, phase: u32) -> vec3<f32> {
    let velocity = place.east * wind.x + place.north * wind.y;
    let elapsed = select(clouds.flow[layer].x, clouds.flow[layer].y, phase == 1u);
    return clouds.origin.xyz + relative - velocity * elapsed + clouds.shift[layer * 2u + phase].xyz;
}

fn low_pattern(point: vec3<f32>, up: vec3<f32>, form: f32, footprint: f32, far: f32) -> f32 {
    let meso = flat_noise(point, up, 480000.0, footprint, true).z;
    if far >= 1.0 {
        return meso;
    }
    let heaped = flat_noise(point, up, 40000.0, footprint, false);
    var fine = heaped.x;
    if form < 0.66 {
        let cells = flat_noise(point, up, 60000.0, footprint, false).y;
        if form < 0.3333 {
            let sheet = flat_noise(point, up, 96000.0, footprint, true).x;
            fine = quantile_sum(sheet, cells, form * 3.0);
        } else {
            fine = quantile_sum(cells, heaped.x, saturate(form * 3.0 - 1.0));
        }
    }
    return quantile_sum(fine, meso, mix(0.14, 1.0, far));
}

fn middle_pattern(point: vec3<f32>, up: vec3<f32>, form: f32, footprint: f32, far: f32) -> f32 {
    let meso = flat_noise(point.zxy, up.zxy, 480000.0, footprint, true).z;
    if far >= 1.0 {
        return meso;
    }
    let puffs = flat_noise(point, up, 24000.0, footprint, false).z;
    let sheet = flat_noise(point.yzx, up.yzx, 96000.0, footprint, true).x;
    return quantile_sum(quantile_sum(puffs, sheet, form), meso, mix(0.2, 1.0, far));
}

fn fibres(point: vec3<f32>, place: Place, wind: vec2<f32>, footprint: f32) -> f32 {
    var turns = array<vec2<f32>, 9>(
        vec2<f32>(4.0, 0.0), vec2<f32>(4.0, 2.0), vec2<f32>(3.0, 3.0), vec2<f32>(2.0, 4.0),
        vec2<f32>(0.0, 4.0), vec2<f32>(-2.0, 4.0), vec2<f32>(-3.0, 3.0), vec2<f32>(-4.0, 2.0),
        vec2<f32>(-4.0, 0.0),
    );
    let velocity = place.east * wind.x + place.north * wind.y + place.east * 0.01;
    let weight = plane_weights(place.up);
    let level = flat_level(footprint, 120000.0);
    let planes = array<vec2<f32>, 3>(point.yz, point.xz, point.xy);
    let flows = array<vec2<f32>, 3>(velocity.yz, velocity.xz, velocity.xy);
    var value = 0.0;
    for (var axis = 0u; axis < 3u; axis += 1u) {
        if weight[axis] <= 0.0 {
            continue;
        }
        let angle = atan2(flows[axis].y, flows[axis].x);
        let step = fract(angle / (TURN * 0.5)) * 8.0;
        let index = min(u32(step), 7u);
        var sampled = vec2<f32>(0.0);
        for (var side = 0u; side < 2u; side += 1u) {
            let turn = turns[index + side];
            let plane = planes[axis];
            let uv = vec2<f32>(dot(turn, plane), turn.x * plane.y - turn.y * plane.x) / 480000.0;
            sampled[side] = textureSampleLevel(placement_map, repeat_sampler, uv, level).w;
        }
        value += weight[axis] * quantile_sum(sampled.x, sampled.y, fract(step));
    }
    return value;
}

fn high_pattern(point: vec3<f32>, place: Place, sky: Sky, footprint: f32) -> f32 {
    let form = sky.form.z;
    let grains = flat_noise(point, place.up, 30000.0, footprint, true).y;
    if form < 0.5 {
        let streaks = fibres(point, place, sky.wind_high, footprint);
        return quantile_sum(streaks, grains, saturate(form * 2.0));
    }
    let veil = flat_noise(point.zxy, place.up.zxy, 160000.0, footprint, true).x;
    return quantile_sum(grains, veil, saturate(form * 2.0 - 1.0));
}

fn edge_width(footprint: f32) -> f32 {
    return mix(0.05, 0.45, smoothstep(2500.0, 20000.0, footprint));
}
