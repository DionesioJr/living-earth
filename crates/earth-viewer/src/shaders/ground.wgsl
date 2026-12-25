struct GroundRings {
    rings: array<vec4<f32>, 3>,
    east: vec4<f32>,
    north: vec4<f32>,
    loaded: vec4<u32>,
}

@group(0) @binding(10) var<uniform> ground_rings: GroundRings;
@group(0) @binding(11) var ground_colors: texture_2d_array<f32>;
@group(0) @binding(12) var ground_classes: texture_2d<f32>;
@group(0) @binding(13) var ground_details: texture_2d_array<f32>;
@group(0) @binding(14) var ground_sampler: sampler;

const RING_TILES: f32 = 4.0;
const EDGE_TILES: f32 = 0.3;
const DETAIL_NEAR_M: f32 = 40.0;
const DETAIL_GONE_M: f32 = 160.0;
const DETAIL_REPEAT_M: array<f32, 5> = array<f32, 5>(3.0, 4.0, 3.5, 3.0, 4.5);
const DETAIL_STRENGTH: array<f32, 5> = array<f32, 5>(0.75, 0.7, 0.45, 0.45, 0.4);
const SOIL_LAYER: i32 = 1;
const CONCRETE_LAYER: i32 = 2;
const ASPHALT_LAYER: i32 = 4;

fn ground_offset(view_position: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(
        dot(view_position, ground_rings.east.xyz),
        -dot(view_position, ground_rings.north.xyz),
    );
}

fn slot_loaded(ring: i32, at: vec2<f32>) -> bool {
    let slot = vec2<i32>(floor(at)) & vec2<i32>(3);
    return (ground_rings.loaded[ring] & (1u << u32(slot.y * 4 + slot.x))) != 0u;
}

fn scattered(level: f32) -> vec2<f32> {
    return fract(sin(vec2<f32>(3.0, 7.0) * level) * vec2<f32>(113.1, 271.9));
}

fn lattice(cell: vec2<f32>, period: vec2<f32>) -> f32 {
    let wrapped = cell - period * floor(cell / period);
    return fract(sin(dot(wrapped, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn patches(at: vec2<f32>, period: vec2<f32>) -> f32 {
    let cell = floor(at);
    let part = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), at - cell);
    let top = mix(lattice(cell, period), lattice(cell + vec2<f32>(1.0, 0.0), period), part.x);
    let bottom = mix(
        lattice(cell + vec2<f32>(0.0, 1.0), period),
        lattice(cell + vec2<f32>(1.0, 1.0), period),
        part.x,
    );
    return mix(top, bottom, part.y);
}

struct DetailPlace {
    meters: vec2<f32>,
    across: vec2<f32>,
    down: vec2<f32>,
}

fn detail_value(layer: i32, place: DetailPlace) -> f32 {
    var repeats = DETAIL_REPEAT_M;
    let tile = vec2<f32>(ground_rings.east.w, ground_rings.north.w);
    let per_tile = max(round(tile / repeats[layer]), vec2<f32>(1.0));
    let uv = place.meters * per_tile;
    let across = place.across * per_tile;
    let down = place.down * per_tile;
    let level = patches(uv * 0.25, per_tile) * 8.0;
    let first = floor(level);
    let a = textureSampleGrad(ground_details, ground_sampler, uv + scattered(first), layer, across, down).r;
    let b = textureSampleGrad(ground_details, ground_sampler, uv + scattered(first + 1.0), layer, across, down).r;
    return mix(a, b, smoothstep(0.2, 0.8, level - first - 0.1 * (a - b)));
}

fn detail_factor(layer: i32, place: DetailPlace, fade: f32) -> f32 {
    var strengths = DETAIL_STRENGTH;
    let grain = detail_value(layer, place) / 0.502;
    return mix(1.0, grain, strengths[layer] * fade);
}

fn detail_place(offset: vec2<f32>, across: vec2<f32>, down: vec2<f32>) -> DetailPlace {
    return DetailPlace(ground_rings.rings[0].xy + offset, across, down);
}

fn ground_surface(view_position: vec3<f32>) -> vec4<f32> {
    let offset = ground_offset(view_position);
    let across = dpdx(offset);
    let down = dpdy(offset);
    var color = vec3<f32>(0.0);
    var cover = 0.0;
    for (var ring = 2; ring >= 0; ring--) {
        let scale = 1.0 / f32(1 << u32(ring));
        let inside = offset * scale - ground_rings.rings[ring].zw;
        let edge = min(min(inside.x, inside.y), RING_TILES - max(inside.x, inside.y));
        let at = ground_rings.rings[ring].xy + offset * scale;
        if edge <= 0.0 || !slot_loaded(ring, at) {
            continue;
        }
        let found = textureSampleGrad(
            ground_colors,
            ground_sampler,
            at / RING_TILES,
            ring,
            across * scale / RING_TILES,
            down * scale / RING_TILES,
        ).rgb;
        let weight = smoothstep(0.0, EDGE_TILES, edge);
        color = mix(color, found, weight);
        cover = mix(cover, 1.0, weight);
    }
    if cover <= 0.0 {
        return vec4<f32>(0.0);
    }
    color /= cover;
    let fade = 1.0 - smoothstep(DETAIL_NEAR_M, DETAIL_GONE_M, length(view_position));
    let at = ground_rings.rings[0].xy + offset;
    if fade > 0.0 && slot_loaded(0, at) {
        let weights = textureSampleLevel(ground_classes, ground_sampler, at / RING_TILES, 0.0);
        var parts = array<f32, 5>(
            weights.x,
            weights.y,
            weights.z,
            weights.w,
            clamp(1.0 - weights.x - weights.y - weights.z - weights.w, 0.0, 1.0),
        );
        let place = detail_place(offset, across, down);
        var factor = 0.0;
        for (var layer = 0; layer < 5; layer++) {
            if parts[layer] > 0.02 {
                factor += parts[layer] * detail_factor(layer, place, fade);
            } else {
                factor += parts[layer];
            }
        }
        color *= factor;
    }
    return vec4<f32>(color, cover);
}

fn pavement_code(airport_surface: f32) -> f32 {
    return select(select(0.0, 0.5, airport_surface < 1.5), 1.0, airport_surface < 0.5);
}

fn pavement_grain(view_position: vec3<f32>, surface: f32) -> f32 {
    let offset = ground_offset(view_position);
    let across = dpdx(offset);
    let down = dpdy(offset);
    let fade = 1.0 - smoothstep(DETAIL_NEAR_M, DETAIL_GONE_M, length(view_position));
    if fade <= 0.0 || ground_rings.east.w <= 0.0 {
        return 1.0;
    }
    var layer = ASPHALT_LAYER;
    if surface < -0.25 || (surface > 0.25 && surface <= 0.75) {
        layer = CONCRETE_LAYER;
    } else if surface > 0.75 {
        layer = SOIL_LAYER;
    }
    return detail_factor(layer, detail_place(offset, across, down), fade);
}
