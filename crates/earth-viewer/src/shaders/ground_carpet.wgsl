struct Settings {
    mip_bias: f32,
    distance_scale: f32,
    density: f32,
}

@group(1) @binding(0) var leaf_color: texture_2d_array<f32>;
@group(1) @binding(1) var leaf_sampler: sampler;
@group(1) @binding(2) var<uniform> settings: Settings;

struct CellInput {
    @builtin(vertex_index) index: u32,
    @location(0) place: vec4<f32>,
    @location(1) heights: vec4<f32>,
    @location(2) span: vec2<f32>,
    @location(3) ground: vec4<f32>,
    @location(4) coverage: vec4<f32>,
    @location(5) traits: vec4<f32>,
    @location(7) offset: vec3<f32>,
    @location(8) east: vec3<f32>,
    @location(9) north: vec3<f32>,
    @location(10) up: vec3<f32>,
}

struct CellOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) up: vec3<f32>,
    @location(2) ground: vec3<f32>,
    @location(3) local: vec2<f32>,
    @location(4) card: vec2<f32>,
    @location(5) coverage: f32,
    @location(6) @interpolate(flat) traits: vec4<f32>,
    @location(7) @interpolate(flat) kind: vec2<f32>,
    @location(8) slope: vec3<f32>,
}

const SWARD_LAYER: i32 = 15;
const FALLEN_LAYER: i32 = 16;
const TILE_M: f32 = 1.3;
const END_M: f32 = 750.0;

fn value_noise(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let part = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), at - cell);
    let hashed = fract(sin(vec4<f32>(
        dot(cell, vec2<f32>(127.1, 311.7)),
        dot(cell + vec2<f32>(1.0, 0.0), vec2<f32>(127.1, 311.7)),
        dot(cell + vec2<f32>(0.0, 1.0), vec2<f32>(127.1, 311.7)),
        dot(cell + vec2<f32>(1.0, 1.0), vec2<f32>(127.1, 311.7)),
    )) * 43758.5453);
    return mix(mix(hashed.x, hashed.y, part.x), mix(hashed.z, hashed.w, part.x), part.y);
}

fn under_the_sky(view_position: vec3<f32>, normal: vec3<f32>, up: vec3<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let relief = clamp(1.0 + 1.3 * (dot(normal, globals.relief_light) - dot(up, globals.relief_light)), 0.35, 2.0);
    var light = vec3<f32>(1.15 * relief);
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(up, globals.sun_direction);
        let direct = max(1.0 + 1.3 * (dot(normal, globals.sun_direction) - elevation), 0.0);
        let level = 0.32 + 1.05 * pow(max(elevation, 0.0), 0.6);
        let sunlight = level * mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        let night = vec3<f32>(0.065, 0.085, 0.16) * relief;
        light = mix(night, sunlight * min(0.72 * direct + 0.28 * relief, 2.0), daylight_on(up));
    }
    return albedo * light * cast_shadow(view_position + up * 0.2, normal);
}

fn four(values: vec4<f32>, across: vec2<f32>) -> f32 {
    return mix(mix(values.x, values.y, across.x), mix(values.z, values.w, across.x), across.y);
}

fn repeated(uv: vec2<f32>, layer: i32) -> vec4<f32> {
    let sharpening = exp2(settings.mip_bias);
    return textureSampleGrad(leaf_color, leaf_sampler, fract(uv), layer, dpdx(uv) * sharpening, dpdy(uv) * sharpening);
}

@vertex
fn vertex_main(input: CellInput) -> CellOutput {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 1.0),
    );
    let is_clump = input.index >= 6u;
    let corner = corners[input.index % 6u];
    var across = corner;
    let seed = input.traits.x;
    if is_clump {
        across = vec2<f32>(fract(seed * 7.31), fract(seed * 13.17));
    }
    let x = input.place.x + input.span.x * across.x;
    let y = input.place.y + input.span.y * (1.0 - across.y);
    let height = four(input.heights, across);
    let ground_point = input.offset + input.east * x + input.north * y
        + input.up * (input.place.z + height * globals.exaggeration);
    let distance = length(ground_point) / settings.distance_scale;
    var position = ground_point + input.up * (0.05 + distance * 0.0022);
    var output: CellOutput;
    var card = vec2<f32>(0.0);
    var coverage = four(input.coverage, across);
    var shown = true;
    if is_clump {
        let grassy = input.traits.z * coverage;
        let appear = smoothstep(14.0, 34.0, distance) * (1.0 - smoothstep(260.0, 400.0, distance));
        shown = fract(seed * 29.0) < grassy * appear * min(settings.density, 1.0);
        let side = normalize(cross(input.up, ground_point));
        let tall = 0.16 + 0.42 * input.traits.w + 0.16 * fract(seed * 5.7);
        let wide = max(input.span.x, 1.6) * (0.55 + 0.35 * fract(seed * 3.3));
        card = vec2<f32>(corner.x, 1.0 - corner.y);
        position += side * (card.x - 0.5) * wide + input.up * (card.y * tall - 0.03);
        coverage = 1.0;
    }
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    if !shown {
        output.clip = vec4<f32>(0.0);
    }
    output.view_position = position;
    let rise = vec2<f32>(
        (input.heights.y - input.heights.x + input.heights.w - input.heights.z) / (2.0 * max(input.span.x, 0.1)),
        (input.heights.x - input.heights.z + input.heights.y - input.heights.w) / (2.0 * max(input.span.y, 0.1)),
    ) * globals.exaggeration;
    output.slope = normalize(input.up - input.east * rise.x - input.north * rise.y);
    output.up = input.up;
    output.ground = input.ground.rgb * input.ground.rgb;
    output.local = vec2<f32>(x, y);
    output.card = card;
    output.coverage = coverage;
    output.traits = vec4<f32>(seed, input.traits.w, input.ground.w, distance);
    output.kind = vec2<f32>(input.traits.y * 255.0, select(0.0, 1.0, is_clump));
    return output;
}

@fragment
fn fragment_main(input: CellOutput) -> @location(0) vec4<f32> {
    let fallen = input.kind.x > 0.5;
    let layer = select(SWARD_LAYER, FALLEN_LAYER, fallen);
    let turned = vec2<f32>(input.local.x * 0.8 - input.local.y * 0.6, input.local.x * 0.6 + input.local.y * 0.8);
    let near = repeated(input.local / TILE_M, layer);
    let broad = repeated(turned / (TILE_M * 3.7), layer);
    let mean = textureSampleLevel(leaf_color, leaf_sampler, vec2<f32>(0.5), layer, 9.0);
    let patches = value_noise(input.local * 0.33);
    let grain = value_noise(input.local * 2.1);
    let distance = input.traits.w;
    let view_distance = length(input.view_position);
    let up = normalize(input.up);
    let dryness = smoothstep(0.45, 0.8, input.traits.z + (patches - 0.5) * 0.5);
    let ground = input.ground * mix(vec3<f32>(1.0), vec3<f32>(1.22, 1.08, 0.82), dryness);
    let is_clump = input.kind.y > 0.5;
    let slope = normalize(input.slope);
    var albedo: vec3<f32>;
    var normal = slope;
    var opacity = 1.0;
    if is_clump {
        let lean = input.card.x * 17.0 + input.traits.x * 40.0 + input.card.y * (value_noise(vec2<f32>(input.card.x * 6.0, input.traits.x * 50.0)) - 0.5) * 5.0;
        let tall = 0.25 + 0.75 * value_noise(vec2<f32>(lean * 1.7, input.traits.x * 9.0));
        let blade = abs(fract(lean) - 0.5) * 2.0;
        let edge = 1.0 - smoothstep(0.55, 0.92, input.card.y / max(tall * (1.0 - pow(abs(input.card.x - 0.5) * 2.0, 3.0)), 0.001));
        opacity = edge * step(blade, 0.85 - 0.45 * input.card.y);
        albedo = ground * vec3<f32>(0.9, 1.08, 0.82) * mix(0.55, 1.45, input.card.y) * (0.85 + 0.3 * value_noise(vec2<f32>(lean, 3.0)));
    } else {
        let ragged = value_noise(input.local * 0.55 + vec2<f32>(3.0, 29.0));
        let threshold = input.coverage + (near.a - 0.55) * 0.45 + (grain - 0.5) * 0.35 + (ragged - 0.5) * 0.6;
        opacity = step(0.55, threshold);
        opacity *= 1.0 - step(1.0 - smoothstep(END_M * 0.65, END_M, distance), screen_noise(input.clip.xy));
        let tones = vec3<f32>(0.3, 0.6, 0.1);
        let detail = dot(near.rgb, tones) / max(dot(mean.rgb, tones), 0.001);
        let hue = mix(vec3<f32>(1.0), near.rgb / max(dot(near.rgb, tones), 0.001), select(0.55, 0.55, fallen));
        let close = ground * hue * clamp(0.3 + 0.7 * detail, 0.3, 1.7) * mix(0.66, 0.92, near.a);
        let broad_detail = dot(broad.rgb, tones) / max(dot(mean.rgb, tones), 0.001);
        let clumps = value_noise(input.local * 0.9 + vec2<f32>(13.0, 71.0));
        let greener = mix(vec3<f32>(1.0), vec3<f32>(0.9, 1.1, 0.82), select(1.0, 0.0, fallen));
        let wide = ground * greener * (0.82 + 0.4 * patches) * mix(1.0, broad_detail, 0.35) * (0.75 + 0.55 * clumps) * (0.92 + 0.16 * grain);
        albedo = mix(close, wide, smoothstep(12.0, 90.0, view_distance));
        if fallen {
            let dead = mix(near.rgb * 1.15, vec3<f32>(0.07, 0.05, 0.028), 0.3);
            albedo = mix(albedo, dead * mix(0.7, 1.0, near.a), 0.8 * (1.0 - smoothstep(20.0, 120.0, view_distance)));
        }
        let bumps = vec2<f32>(
            value_noise(input.local * 1.3 + vec2<f32>(31.0, 7.0)),
            value_noise(input.local * 1.3 + vec2<f32>(5.0, 53.0)),
        ) - 0.5;
        let side = normalize(cross(slope, up.yzx));
        normal = normalize(slope + (side * bumps.x + cross(slope, side) * bumps.y) * 0.35);
    }
    if opacity < 0.5 {
        discard;
    }
    let color = under_the_sky(input.view_position, normal, up, albedo);
    return vec4<f32>(with_haze(color, view_distance), 1.0);
}
