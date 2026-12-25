struct VertexInput {
    @location(0) place: vec4<f32>,
    @location(1) packed: vec4<f32>,
    @location(2) traits: vec4<f32>,
    @location(3) tile_offset: vec3<f32>,
    @location(4) height_reach: f32,
    @location(5) tile_east: vec3<f32>,
    @location(6) tile_north: vec3<f32>,
    @location(7) tile_up: vec3<f32>,
    @location(8) ground_slope: vec4<f32>,
    @location(9) offset: vec4<f32>,
    @location(10) normal: vec4<f32>,
    @location(11) uv: vec2<f32>,
    @location(12) fade: vec4<f32>,
    @location(13) widening: f32,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) shade: f32,
    @location(4) up: vec3<f32>,
    @location(5) @interpolate(flat) traits: vec4<f32>,
    @location(6) @interpolate(flat) shown: vec2<f32>,
}

@group(1) @binding(0) var leaves: texture_2d<f32>;
@group(1) @binding(1) var leaves_sampler: sampler;

const HALF_TURN: f32 = 3.14159265;
const TALLEST_TREE_M: f32 = 64.0;
const WIDEST_CROWN_RADIUS_M: f32 = 32.0;
const CROWN_OVERLAP: f32 = 1.1;
const WOOD: f32 = 0.0;
const SHADOW: f32 = 2.0;
const MASS: f32 = 3.0;
const MANGROVE: f32 = 4.0;
const PALM: f32 = 5.0;

fn turned(vector: vec3<f32>, turn: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(vector.x * turn.x - vector.y * turn.y, vector.x * turn.y + vector.y * turn.x, vector.z);
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let east = normalize(input.tile_east);
    let north = normalize(input.tile_north);
    let angle = input.packed.w * HALF_TURN;
    let turn = vec2<f32>(cos(angle), sin(angle));
    let height = input.traits.x * TALLEST_TREE_M;
    let radius = input.traits.y * WIDEST_CROWN_RADIUS_M * CROWN_OVERLAP * input.widening;
    let material = input.place.w;
    let foot = input.tile_offset
        + input.tile_east * input.packed.x + input.tile_north * input.packed.y
        + up * input.packed.z * input.height_reach * globals.exaggeration;

    let distance = length(foot);
    let shown = vec2<f32>(
        clamp((distance - input.fade.x) / input.fade.y, 0.0, 1.0),
        clamp((distance - input.fade.z) / input.fade.w, 0.0, 1.0),
    );

    let local = turned(input.place.xyz, turn) * vec3<f32>(radius, radius, height)
        + turned(input.offset.xyz, turn) * radius;
    let rise = (dot(local.xy, input.ground_slope.xy) + local.z) * globals.exaggeration;
    var position = foot + east * local.x + north * local.y + up * rise;

    let wind = globals.waves[0];
    let wave_number = length(wind.xyz);
    if globals.wave_amplitude > 0.0 && wave_number > 0.0 {
        let downwind = wind.xyz / wave_number;
        let phase = dot(wind.xyz, position) + wind.w + input.packed.w * 2.0;
        let flutter = sin(phase * 3.0 + dot(input.offset.xyz, vec3<f32>(7.0, 11.0, 13.0))) * 0.25;
        let strength = min(globals.wave_amplitude, 1.0) * 0.3;
        position += downwind * (sin(phase) + flutter) * input.normal.w * strength;
    }
    if material == SHADOW {
        let elevation = dot(up, globals.sun_direction);
        if globals.uses_real_sun > 0.5 && elevation > 0.0 {
            let level = globals.sun_direction - up * elevation;
            position -= level / max(elevation, 0.4) * height * 0.45;
        }
        position += up * 0.7;
    }

    let normal = turned(input.normal.xyz, turn);
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    if shown.x <= 0.0 || shown.y >= 1.0 {
        output.clip = vec4<f32>(0.0);
    }
    output.view_position = position;
    output.normal = east * normal.x + north * normal.y + up * normal.z;
    output.uv = input.uv;
    output.shade = input.offset.w;
    output.up = up;
    output.traits = vec4<f32>(material, round(input.traits.z * 255.0), input.traits.w, height);
    output.shown = shown;
    return output;
}

fn bark(species: f32, uv: vec2<f32>, height: f32) -> vec3<f32> {
    var color = vec3<f32>(0.105, 0.078, 0.055);
    if species == MANGROVE {
        color = vec3<f32>(0.085, 0.070, 0.055);
    } else if species == PALM {
        color = vec3<f32>(0.20, 0.17, 0.13) * (0.75 + 0.25 * step(0.3, fract(uv.y * height * 3.0)));
    }
    let around = uv.x * 2.0 * HALF_TURN;
    let along = uv.y * height;
    let grain = sin(around * 7.0 + 2.0 * sin(along * 1.3)) * sin(around * 3.0 - along * 0.6 + sin(along * 4.1));
    return color * (1.0 + 0.3 * grain);
}

fn daylight_on(up: vec3<f32>) -> f32 {
    if globals.uses_real_sun > 0.5 {
        return smoothstep(-0.10, 0.10, dot(up, globals.sun_direction));
    }
    return 1.0;
}

fn lit(input: VertexOutput, albedo: vec3<f32>, is_leaf: f32) -> vec3<f32> {
    let normal = normalize(input.normal);
    let up = normalize(input.up);
    let shade = input.shade;
    let sky_view = (0.72 + 0.28 * dot(normal, up)) * shade;
    if globals.uses_real_sun <= 0.5 {
        let relief = max(dot(normal, globals.relief_light), 0.0);
        return albedo * (0.55 * shade + 0.7 * relief * mix(1.0, shade, 0.6));
    }
    let sun = globals.sun_direction;
    let elevation = dot(up, sun);
    let day = daylight_on(up);
    let above = smoothstep(-0.02, 0.05, elevation);
    let warmth = mix(vec3<f32>(1.0, 0.70, 0.45), vec3<f32>(1.0, 0.97, 0.92), smoothstep(0.0, 0.35, elevation));
    let facing = dot(normal, sun);
    let direct = mix(max(facing, 0.0), clamp((facing + 0.45) / 1.45, 0.0, 1.0), is_leaf) * above;
    let against = pow(max(dot(normalize(input.view_position), sun), 0.0), 3.0);
    let through = is_leaf * above * shade * (0.35 * max(-facing, 0.0) + 0.6 * against);
    let sky = vec3<f32>(0.40, 0.48, 0.60) * sky_view;
    let sunlit = albedo * (sky + warmth * 1.15 * direct * mix(1.0, shade, 0.65))
        + albedo * warmth * vec3<f32>(1.3, 1.6, 0.4) * through;
    let shadow = cast_shadow(input.view_position + sun * input.traits.w * 0.8, up);
    return mix(albedo * vec3<f32>(0.065, 0.085, 0.16) * sky_view, sunlit, day) * shadow;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(leaves, leaves_sampler, input.uv);
    let softness = max(fwidth(texel.a), 0.001);
    let material = input.traits.x;
    if material == SHADOW {
        let spread = 1.0 - smoothstep(0.25, 1.0, length(input.uv));
        let strength = 0.45 * spread * daylight_on(normalize(input.up)) * (1.0 - input.shown.y)
            * (1.0 - shadow_coverage(input.view_position));
        return vec4<f32>(0.0, 0.0, 0.0, strength);
    }
    let noise = fract(52.9829189 * fract(dot(input.clip.xy, vec2<f32>(0.06711056, 0.00583715))));
    if noise >= input.shown.x || noise < input.shown.y {
        discard;
    }
    if material == WOOD {
        let color = lit(input, bark(input.traits.y, input.uv, input.traits.w), 0.0);
        return vec4<f32>(with_haze(color, length(input.view_position)), 1.0);
    }
    var coverage = 1.0;
    var albedo = texel.rgb;
    if material == MASS {
        albedo = texel.rgb * (0.65 + 0.45 * texel.a);
    } else {
        coverage = clamp((texel.a - 0.5) / softness + 0.5, 0.0, 1.0);
        if coverage < 0.05 {
            discard;
        }
    }
    let variation = input.traits.z;
    let tint = mix(vec3<f32>(0.72, 0.86, 0.90), vec3<f32>(1.30, 1.16, 0.80), variation);
    let color = lit(input, albedo * tint, 1.0);
    return vec4<f32>(with_haze(color, length(input.view_position)), coverage);
}
