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

const WOOD: f32 = 0.0;
const LEAF: f32 = 1.0;
const SHADOW: f32 = 2.0;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let east = normalize(input.tile_east);
    let north = normalize(input.tile_north);
    let angle = input.packed.w * HALF_TURN;
    let turn = vec2<f32>(cos(angle), sin(angle));
    let height = input.traits.x * TALLEST_TREE_M;
    let radius = input.traits.y * WIDEST_CROWN_RADIUS_M * CROWN_OVERLAP;
    let material = input.place.w;
    let foot = input.tile_offset
        + input.tile_east * input.packed.x + input.tile_north * input.packed.y
        + up * input.packed.z * input.height_reach * globals.exaggeration;

    let shown = faded(length(foot), input.fade);
    var stretch = clamp(height / (max(radius, 0.1) * ASPECT), 0.8, 1.4);
    if material == SHADOW {
        stretch = 1.0;
    }

    let local = turned(input.place.xyz, turn) * vec3<f32>(radius, radius, height)
        + turned(input.offset.xyz, turn) * vec3<f32>(radius, radius, radius * stretch);
    let rise = (dot(local.xy, input.ground_slope.xy) * input.place.z + local.z) * globals.exaggeration;
    var position = foot + east * local.x + north * local.y + up * rise;

    let wind = globals.waves[0];
    let wave_number = length(wind.xyz);
    if globals.wave_amplitude > 0.0 && wave_number > 0.0 {
        let downwind = wind.xyz / wave_number;
        let phase = dot(wind.xyz, position) + wind.w + input.packed.w * 2.0;
        let flutter = sin(phase * 3.0 + dot(input.place.xyz, vec3<f32>(17.0, 23.0, 29.0))) * 0.3;
        let strength = min(globals.wave_amplitude, 1.0) * 0.22;
        position += downwind * (sin(phase) + flutter) * input.normal.w * strength;
    }
    if material == SHADOW {
        let elevation = dot(up, globals.sun_direction);
        if globals.uses_real_sun > 0.5 && elevation > 0.0 {
            let level = globals.sun_direction - up * elevation;
            position -= level / max(elevation, 0.4) * height * 0.45;
        }
        position += up * 0.5;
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

fn bark_layer(species: f32) -> i32 {
    if species > 4.5 {
        return 3;
    }
    if species > 3.5 {
        return 2;
    }
    if species > 1.5 {
        return 1;
    }
    return 0;
}

fn bumped(base: vec3<f32>, position: vec3<f32>, uv: vec2<f32>, sample: vec3<f32>, strength: f32) -> vec3<f32> {
    let first = dpdx(position);
    let second = dpdy(position);
    let uv_first = dpdx(uv);
    let uv_second = dpdy(uv);
    let face = normalize(cross(first, second));
    let across = cross(second, face);
    let along = cross(face, first);
    let tangent = across * uv_first.x + along * uv_second.x;
    let bitangent = across * uv_first.y + along * uv_second.y;
    let scale = inverseSqrt(max(max(dot(tangent, tangent), dot(bitangent, bitangent)), 1.0e-20));
    let map = sample * 2.0 - 1.0;
    return normalize(base + (tangent * map.x - bitangent * map.y) * scale * strength);
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let material = input.traits.x;
    let species = input.traits.y;
    let bias = settings.mip_bias;
    let leaf = textureSampleBias(leaf_color, leaf_sampler, input.uv, i32(species), bias);
    let leaf_bump = textureSampleBias(leaf_normal, leaf_sampler, input.uv, i32(species), bias).rgb;
    let bark = textureSampleBias(bark_color, bark_sampler, input.uv, bark_layer(species), bias).rgb;
    let bark_bump = textureSampleBias(bark_normal, bark_sampler, input.uv, bark_layer(species), bias).rgb;
    let softness = max(fwidth(leaf.a), 0.001);
    let base = normalize(input.normal);
    let is_wood = material == WOOD;
    let normal = bumped(
        base,
        input.view_position,
        input.uv,
        select(leaf_bump, bark_bump, is_wood),
        select(0.6, 1.0, is_wood),
    );
    let up = normalize(input.up);
    if material == SHADOW {
        let spread = 1.0 - smoothstep(0.25, 1.0, length(input.uv));
        let strength = 0.45 * spread * daylight_on(up) * (1.0 - input.shown.y)
            * (1.0 - shadow_coverage(input.view_position));
        return vec4<f32>(0.0, 0.0, 0.0, strength);
    }
    let noise = screen_noise(input.clip.xy);
    if noise >= input.shown.x || noise < input.shown.y {
        discard;
    }
    let distance = length(input.view_position);
    if is_wood {
        var albedo = bark * 1.1;
        if species < 1.5 {
            albedo = bark * 0.85;
        } else if species > 3.5 && species < 4.5 {
            albedo = bark * 1.9;
        }
        let color = lit(input.view_position, normal, up, albedo, input.shade, 0.0, input.traits.w);
        return vec4<f32>(with_haze(color, distance), 1.0);
    }
    let coverage = clamp((leaf.a - 0.5) / softness + 0.5, 0.0, 1.0);
    if coverage < 0.05 {
        discard;
    }
    let albedo = leaf.rgb * crown_tint(input.traits.z);
    let color = lit(input.view_position, normal, up, albedo, input.shade, 1.0, input.traits.w);
    return vec4<f32>(with_haze(color, distance), coverage);
}
