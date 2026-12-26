struct Settings {
    mip_bias: f32,
    distance_scale: f32,
    density: f32,
}

@group(1) @binding(0) var leaf_color: texture_2d_array<f32>;
@group(1) @binding(1) var leaf_sampler: sampler;
@group(1) @binding(2) var<uniform> settings: Settings;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) extra: vec4<f32>,
    @location(4) place: vec4<f32>,
    @location(5) ground: vec4<f32>,
    @location(6) traits: vec4<f32>,
    @location(7) offset: vec3<f32>,
    @location(8) east: vec3<f32>,
    @location(9) north: vec3<f32>,
    @location(10) up: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) occlusion: f32,
    @location(4) up: vec3<f32>,
    @location(5) ground: vec3<f32>,
    @location(6) @interpolate(flat) kind: vec4<u32>,
    @location(7) @interpolate(flat) traits: vec4<f32>,
}

const LEAF: f32 = 1.0;
const BLADE: u32 = 1u;
const SOLID: u32 = 2u;
const BLOOM: u32 = 3u;
const GRASS_GROUP: u32 = 0u;
const LOW_GROUP: u32 = 1u;
const LAWN_GROUP: u32 = 2u;
const SHRUB_GROUP: u32 = 3u;
const LITTER_GROUP: u32 = 5u;
const SWARD_GROUP: u32 = 7u;
const SILVER: u32 = 1u;
const DARK: u32 = 2u;
const PARCHED: u32 = 3u;

fn reach_of(group: u32) -> vec3<f32> {
    var table = array<vec3<f32>, 8>(
        vec3<f32>(13.0, 90.0, 1.35),
        vec3<f32>(10.0, 55.0, 1.5),
        vec3<f32>(9.0, 50.0, 1.5),
        vec3<f32>(60.0, 150.0, 1.0),
        vec3<f32>(22.0, 70.0, 1.3),
        vec3<f32>(10.0, 40.0, 1.5),
        vec3<f32>(90.0, 240.0, 1.0),
        vec3<f32>(9.0, 30.0, 1.4),
    );
    return table[min(group, 7u)];
}

fn kept(reach: vec3<f32>, distance: f32) -> f32 {
    let thinned = min(pow(reach.x / max(distance, 0.001), reach.z), 1.0);
    return thinned * (1.0 - smoothstep(reach.y * 0.7, reach.y, distance));
}

fn swayed(position: vec3<f32>, weight: f32, east: vec3<f32>, north: vec3<f32>, seed: f32) -> vec3<f32> {
    let wind = globals.waves[0];
    let wave_number = length(wind.xyz);
    var downwind = normalize(east * 0.8 + north * 0.6);
    var gust = 0.4;
    var flutter = 0.0;
    if globals.wave_amplitude > 0.0 && wave_number > 0.0 {
        downwind = wind.xyz / wave_number;
        let along = dot(downwind, position);
        let across = dot(cross(downwind, normalize(cross(east, north))), position);
        let beat = wind.w * 1.6;
        gust = 0.55 + 0.45 * sin(along * 0.55 + beat + 2.0 * sin(across * 0.23)) + 0.2 * sin(along * 1.9 + beat * 2.3 + seed * 6.0);
        flutter = sin(beat * 7.0 + seed * 40.0 + along * 9.0) * 0.18;
        gust = (gust + flutter) * clamp(globals.wave_amplitude * 1.5, 0.15, 1.0);
    }
    return downwind * gust * weight;
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let east = input.east;
    let north = input.north;
    let up = input.up;
    let root = input.offset + east * input.place.x + north * input.place.y
        + up * (input.place.z + input.place.w * globals.exaggeration);
    let group = u32(round(input.traits.w * 255.0));
    let reach = reach_of(group);
    let distance = length(root) / settings.distance_scale;
    let share = kept(reach, distance) * settings.density;
    let rank = input.traits.z;
    let shown = clamp((share * 1.12 - rank) / (0.12 * share + 0.004), 0.0, 1.0);
    let size = 0.25 + input.traits.y * 1.75;
    var widen = min(inverseSqrt(max(share, 0.04)), 3.2);
    if group == 3u || group == 6u {
        widen = 1.0;
    }
    let turn = input.traits.x * 6.2831853;
    let spin = vec2<f32>(cos(turn), sin(turn));
    var local = input.position;
    local = vec3<f32>(local.x * spin.x - local.y * spin.y, local.x * spin.y + local.y * spin.x, local.z);
    local *= vec3<f32>(size * widen, size * widen, size * shown);
    let height = input.position.z * size;
    var position = root + east * local.x + north * local.y + up * local.z;
    let sway = input.normal.w * input.normal.w;
    position += swayed(position, input.normal.w * min(height, 1.6) * 0.22 * shown, east, north, input.traits.x);
    position -= up * sway * height * 0.03;
    let normal = vec3<f32>(
        input.normal.x * spin.x - input.normal.y * spin.y,
        input.normal.x * spin.y + input.normal.y * spin.x,
        input.normal.z,
    );
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    if shown <= 0.0 {
        output.clip = vec4<f32>(0.0);
    }
    output.view_position = position;
    output.normal = east * normal.x + north * normal.y + up * normal.z;
    output.uv = input.uv;
    output.occlusion = input.extra.y * input.extra.y * 0.55 + input.extra.y * 0.45;
    output.occlusion *= mix(0.55, 1.0, input.ground.w);
    output.up = up;
    output.ground = input.ground.rgb * input.ground.rgb;
    output.kind = vec4<u32>(
        u32(round(input.extra.x * 255.0)),
        u32(round(input.extra.z * 255.0)),
        u32(round(input.extra.w * 255.0)),
        group,
    );
    let material = output.kind.y;
    let is_textured = material != BLADE && (material != SOLID || output.kind.z == 5u);
    output.traits = vec4<f32>(select(0.0, LEAF, is_textured), f32(output.kind.x), height, input.traits.x);
    return output;
}

fn tone_color(tone: u32) -> vec3<f32> {
    var table = array<vec3<f32>, 6>(
        vec3<f32>(0.085, 0.150, 0.030),
        vec3<f32>(0.320, 0.250, 0.105),
        vec3<f32>(0.470, 0.340, 0.130),
        vec3<f32>(0.110, 0.070, 0.038),
        vec3<f32>(0.150, 0.120, 0.075),
        vec3<f32>(0.200, 0.130, 0.055),
    );
    return table[min(tone, 5u)];
}

fn bloom_color(tint: u32) -> vec3<f32> {
    var table = array<vec3<f32>, 8>(
        vec3<f32>(0.66, 0.02, 0.30),
        vec3<f32>(0.75, 0.025, 0.02),
        vec3<f32>(0.66, 0.02, 0.30),
        vec3<f32>(0.80, 0.78, 0.66),
        vec3<f32>(0.90, 0.58, 0.015),
        vec3<f32>(0.85, 0.22, 0.008),
        vec3<f32>(0.19, 0.10, 0.42),
        vec3<f32>(0.78, 0.14, 0.32),
    );
    return table[min(tint, 7u)];
}

fn varied(leaf: vec3<f32>, tint: u32) -> vec3<f32> {
    let value = dot(leaf, vec3<f32>(0.3, 0.6, 0.1));
    if tint == SILVER {
        return mix(leaf, vec3<f32>(1.2, 1.55, 1.0) * value, 0.65) * 1.1;
    }
    if tint == DARK {
        return leaf * vec3<f32>(0.55, 0.68, 0.62);
    }
    if tint == PARCHED {
        return mix(leaf, vec3<f32>(1.75, 1.45, 0.7) * value, 0.8);
    }
    return leaf;
}

struct Painted {
    albedo: vec3<f32>,
    coverage: f32,
}

fn painted(input: VertexOutput) -> Painted {
    let layer = i32(input.kind.x);
    let material = input.kind.y;
    let tint = input.kind.z;
    let group = input.kind.w;
    let texel = textureSampleBias(leaf_color, leaf_sampler, input.uv, layer, settings.mip_bias);
    let softness = max(fwidth(texel.a), 0.001);
    var coverage = clamp((texel.a - 0.4) / softness + 0.5, 0.0, 1.0);
    let distance = length(input.view_position);
    let is_grass = group <= LAWN_GROUP || group == SWARD_GROUP;
    let blend = mix(0.3, 0.85, smoothstep(12.0, 110.0, distance));
    let ground = input.ground * 1.15;
    var albedo = texel.rgb;
    if material == BLADE {
        coverage = 1.0;
        var base = tone_color(tint);
        if tint == 0u {
            base = mix(base, vec3<f32>(0.16, 0.19, 0.045), input.traits.w);
        }
        let dryness = select(0.45, 1.0, tint == 0u);
        let far = smoothstep(14.0, 70.0, distance);
        let matched = mix(base, ground * (1.0 + 0.5 * (1.0 - dryness)), max(blend * dryness, far * 0.9));
        let rib = 1.0 - 0.18 * (1.0 - smoothstep(0.0, 0.22, abs(input.uv.x - 0.5)));
        let tip = mix(vec3<f32>(1.0), vec3<f32>(1.45, 1.3, 0.85), smoothstep(0.65, 1.0, input.uv.y) * (1.0 - far));
        albedo = matched * rib * tip * (0.75 + 0.5 * fract(input.traits.w * 7.3));
    } else if material == SOLID {
        if tint == 5u {
            albedo = mix(vec3<f32>(0.19, 0.095, 0.03), vec3<f32>(0.30, 0.22, 0.07), input.traits.w) * (dot(texel.rgb, vec3<f32>(0.3, 0.6, 0.1)) * 3.0 + 0.45);
        } else {
            coverage = 1.0;
            albedo = tone_color(tint) * (0.8 + 0.4 * fract(input.traits.w * 5.1));
        }
    } else if material == BLOOM {
        let value = dot(texel.rgb, vec3<f32>(0.3, 0.6, 0.1));
        albedo = bloom_color(tint) * (0.45 + 2.2 * value);
    } else {
        albedo = texel.rgb * mix(vec3<f32>(0.85, 0.93, 0.88), vec3<f32>(1.2, 1.1, 0.85), input.traits.w);
        albedo = varied(albedo, tint);
        if group == SHRUB_GROUP {
            albedo *= mix(0.5, 0.85, fract(input.traits.w * 3.7));
        }
        if is_grass {
            let value = dot(texel.rgb, vec3<f32>(0.3, 0.6, 0.1));
            albedo = mix(albedo, ground * (0.4 + 5.0 * value), blend * 0.7);
        }
    }
    return Painted(albedo, coverage);
}

@fragment
fn fragment_main(input: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let surface = painted(input);
    if surface.coverage < 0.05 {
        discard;
    }
    let up = normalize(input.up);
    let view = normalize(input.view_position);
    let distance = length(input.view_position);
    var normal = normalize(input.normal);
    if dot(normal, view) > 0.0 {
        normal = -normal;
    }
    let group = input.kind.w;
    var upright = 0.15;
    let is_grass = group <= LAWN_GROUP || group == SWARD_GROUP;
    if is_grass {
        upright = mix(0.45, 0.95, smoothstep(15.0, 90.0, distance));
    }
    normal = normalize(mix(normal, up, upright));
    let shade = clamp(input.occlusion, 0.0, 1.0);
    var leafiness = select(1.0, 0.55, group == SHRUB_GROUP);
    if is_grass {
        leafiness = mix(1.0, 0.3, smoothstep(15.0, 80.0, distance));
    }
    let color = lit(input.view_position, normal, up, surface.albedo, shade, leafiness, max(input.traits.z, 0.3));
    return vec4<f32>(finish(color, input.view_position), surface.coverage);
}
