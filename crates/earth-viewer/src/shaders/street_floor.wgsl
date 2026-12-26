struct StreetDetail {
    complete: f32,
    distance_m: f32,
    unused: vec2<f32>,
}

@group(1) @binding(0) var street_colors: texture_2d_array<f32>;
@group(1) @binding(1) var street_normals: texture_2d_array<f32>;
@group(1) @binding(2) var street_sampler: sampler;
@group(1) @binding(3) var<uniform> street_detail: StreetDetail;

const SIDEWALK: i32 = -1;
const ASPHALT: i32 = 0;
const CONCRETE: i32 = 1;
const SETT: i32 = 2;
const BLOCK: i32 = 3;
const EARTH: i32 = 4;
const GRAVEL: i32 = 5;
const ASPHALT_MAP: i32 = 0;
const CONCRETE_MAP: i32 = 1;
const SETT_MAP: i32 = 2;
const FAN_MAP: i32 = 3;
const EARTH_MAP: i32 = 4;
const GRAVEL_MAP: i32 = 5;
const MAP_METRES: array<f32, 6> = array<f32, 6>(4.04, 3.0, 1.45, 2.5, 2.07, 2.0);
const MAP_MEAN: f32 = 0.216;
const KEPT_HUE: f32 = 0.55;
const FAN_SHARE: u32 = 4u;

struct Road {
    at: vec2<f32>,
    ddx: vec2<f32>,
    ddy: vec2<f32>,
    pixel: vec2<f32>,
    half_width: f32,
    seed: u32,
}

struct Floor {
    color: vec3<f32>,
    normal: vec3<f32>,
    gloss: f32,
    height: f32,
}

fn floor_tone(material: i32) -> vec3<f32> {
    switch material {
        case -1: { return vec3<f32>(0.34, 0.33, 0.31); }
        case 1: { return vec3<f32>(0.29, 0.28, 0.25); }
        case 2: { return vec3<f32>(0.125, 0.120, 0.116); }
        case 3: { return vec3<f32>(0.25, 0.22, 0.20); }
        case 4: { return vec3<f32>(0.265, 0.180, 0.108); }
        case 5: { return vec3<f32>(0.27, 0.235, 0.19); }
        default: { return vec3<f32>(0.112, 0.114, 0.119); }
    }
}

fn hashed(value: u32) -> f32 {
    var state = value * 747796405u + 2891336453u;
    state = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return f32((state >> 22u) ^ state) / 4294967295.0;
}

fn chance(cell: f32, salt: u32, seed: u32) -> f32 {
    return hashed(u32(i32(cell) + 65536) * 2654435761u + seed * 40503u + salt * 97u);
}

fn noise(at: vec2<f32>, seed: u32) -> f32 {
    let shift = vec2<f32>(f32(seed & 255u), f32(seed >> 8u)) * 7.31;
    return patches(at + shift, vec2<f32>(4096.0));
}

fn floor_map(material: i32, seed: u32) -> i32 {
    switch material {
        case -1, 1, 3: { return CONCRETE_MAP; }
        case 2: { return select(SETT_MAP, FAN_MAP, seed % FAN_SHARE == 0u); }
        case 4: { return EARTH_MAP; }
        case 5: { return GRAVEL_MAP; }
        default: { return ASPHALT_MAP; }
    }
}

fn sampled(road: Road, map: i32) -> Floor {
    var metres = MAP_METRES;
    let scale = 1.0 / metres[map];
    let uv = road.at * scale;
    let across = road.ddx * scale;
    let down = road.ddy * scale;
    var offset = vec2<f32>(0.0);
    var other = vec2<f32>(0.0);
    var blend = 0.0;
    if map != SETT_MAP && map != FAN_MAP {
        let level = noise(uv * 0.6, road.seed) * 8.0;
        offset = scattered(floor(level));
        other = scattered(floor(level) + 1.0);
        blend = smoothstep(0.25, 0.75, fract(level));
    }
    var color = textureSampleGrad(street_colors, street_sampler, uv + offset, map, across, down);
    var normal = textureSampleGrad(street_normals, street_sampler, uv + offset, map, across, down).xyz;
    if blend > 0.0 {
        color = mix(color, textureSampleGrad(street_colors, street_sampler, uv + other, map, across, down), blend);
        normal = mix(normal, textureSampleGrad(street_normals, street_sampler, uv + other, map, across, down).xyz, blend);
    }
    var found: Floor;
    found.color = color.rgb / MAP_MEAN;
    found.height = color.a;
    found.normal = normal * 2.0 - 1.0;
    found.gloss = 0.08;
    return found;
}

fn joint(distance_m: f32, width: f32, pixel: f32) -> f32 {
    return covered(distance_m, -0.5 * width, 0.5 * width, pixel);
}

fn to_nearest(at: f32, period: f32) -> f32 {
    return at - round(at / period) * period;
}

fn concrete_slabs(road: Road, found: Floor) -> Floor {
    var slab = found;
    let length = 4.5;
    let index = floor(road.at.y / length);
    let side = select(0.0, 1.0, road.at.x > 0.0);
    slab.color *= 0.9 + 0.2 * chance(index * 2.0 + side, 3u, road.seed);
    var line = joint(to_nearest(road.at.y, length), 0.025, road.pixel.y);
    if road.half_width > 2.8 {
        line = max(line, joint(road.at.x, 0.025, road.pixel.x));
    }
    slab.color *= 1.0 - 0.6 * line;
    return slab;
}

fn paving_blocks(road: Road, found: Floor) -> Floor {
    var block = found;
    let row = floor(road.at.y / 0.11);
    let shifted = road.at.x / 0.22 + 0.5 * (row - 2.0 * floor(row * 0.5));
    let near = clamp(0.11 / road.pixel.y - 0.3, 0.0, 1.0);
    let shade = chance(row * 613.0 + floor(shifted), 5u, road.seed) - 0.5;
    block.color *= 1.0 + 0.3 * shade * near;
    let line = max(
        joint(to_nearest(road.at.y, 0.11), 0.008, road.pixel.y),
        joint((fract(shifted + 0.5) - 0.5) * 0.22, 0.008, road.pixel.x),
    );
    block.color *= 1.0 - 0.5 * line;
    return block;
}

fn walk_slabs(road: Road, found: Floor, wear: f32) -> Floor {
    var slab = found;
    let length = 1.2;
    let index = floor(road.at.y / length);
    let local = vec2<f32>(road.at.x, road.at.y - (index + 0.5) * length);
    slab.color *= 0.92 + 0.16 * chance(index, 7u, road.seed);
    let stain = smoothstep(0.55, 0.85, noise(road.at * vec2<f32>(1.7, 1.1), road.seed + 11u));
    slab.color *= 1.0 - (0.14 + 0.06 * wear) * stain;
    var line = joint(to_nearest(road.at.y, length), 0.018, road.pixel.y);
    if chance(index, 9u, road.seed) < 0.03 + 0.05 * wear {
        let slant = chance(index, 13u, road.seed) - 0.5;
        let wobble = 0.08 * (noise(road.at * 5.0, road.seed) - 0.5);
        line = max(line, joint(local.y - slant * local.x + wobble, 0.014, road.pixel.y));
        line = max(line, joint(local.x + slant * local.y * 0.7 + wobble, 0.012, road.pixel.x) * step(0.0, local.y));
        slab.color *= 0.93;
    }
    slab.color *= 1.0 - 0.55 * line;
    return slab;
}

fn floor_of(road: Road, material: i32, wear: f32) -> Floor {
    var found = sampled(road, floor_map(material, road.seed));
    let brightness = dot(found.color, vec3<f32>(0.2126, 0.7152, 0.0722));
    found.color = mix(vec3<f32>(brightness), found.color, KEPT_HUE) * floor_tone(material);
    switch material {
        case -1: { found = walk_slabs(road, found, wear); }
        case 1: { found = concrete_slabs(road, found); }
        case 2: {
            found.color *= mix(0.55, 1.12, smoothstep(0.1, 0.6, found.height));
            found.normal = normalize(found.normal * vec3<f32>(1.6, 1.6, 1.0));
            found.gloss = 0.22 * smoothstep(0.4, 0.8, found.height);
        }
        case 3: { found = paving_blocks(road, found); }
        case 4, 5: { found.gloss = 0.0; }
        default: {}
    }
    let broad = noise(road.at / vec2<f32>(2.9, 8.3), road.seed + 3u);
    let wide = noise(road.at / vec2<f32>(11.0, 31.0), road.seed + 5u);
    found.color *= 0.86 + 0.16 * broad + 0.12 * wide;
    return found;
}
