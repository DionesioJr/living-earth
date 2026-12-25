@group(1) @binding(0) var cover_texture: texture_2d<f32>;
@group(1) @binding(1) var cloud_sampler: sampler;
@group(1) @binding(2) var pattern_texture: texture_2d<f32>;
@group(1) @binding(2) var cloud_image: texture_2d<f32>;

struct VertexInput {
    @builtin(vertex_index) index: u32,
    @location(0) up: vec3<f32>,
    @location(1) height: f32,
    @location(2) east: vec3<f32>,
    @location(3) farthest_angle: f32,
    @location(4) north: vec3<f32>,
    @location(5) ring_power: f32,
    @location(6) eye: vec3<f32>,
    @location(7) detail: f32,
    @location(8) pattern_origin: vec3<f32>,
    @location(9) shrink: f32,
    @location(10) hidden_side: f32,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) relative: vec3<f32>,
    @location(1) @interpolate(flat) eye: vec3<f32>,
    @location(2) @interpolate(flat) pattern_origin: vec3<f32>,
    @location(3) @interpolate(flat) detail: f32,
    @location(4) @interpolate(flat) shrink: f32,
    @location(5) @interpolate(flat) hidden_side: f32,
}

const PI: f32 = 3.14159265;
const EQUATORIAL_RADIUS: f32 = 6378137.0;
const FLATNESS: f32 = 0.99664719;
const RINGS: f32 = 32.0;
const SEGMENTS: u32 = 96u;
const CLOUD_HEIGHT: f32 = 1500.0;
const HIGHEST_GROUND: f32 = 6000.0;
const WIDE_PERIOD: f32 = 60000.0;
const PUFF_PERIOD: f32 = 15000.0;
const WISP_PERIOD: f32 = 3000.0;
const PATTERN_TEXELS: f32 = 512.0;
const EDGE: f32 = 0.16;

fn cover_coordinates(position: vec3<f32>) -> vec2<f32> {
    let size = vec2<f32>(textureDimensions(cover_texture));
    let up = normalize(position * INVERSE_RADII_SQUARED);
    let longitude = atan2(up.y, up.x) / (2.0 * PI) + 0.5;
    let latitude = 0.5 - asin(clamp(up.z, -1.0, 1.0)) / PI;
    return vec2<f32>(longitude * size.x, latitude * (size.y - 1.0)) + 0.5;
}

fn ground_lift(position: vec3<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(cover_texture));
    let texel = cover_coordinates(position) - 0.5;
    let corner = vec2<i32>(floor(texel));
    let part = fract(texel);
    let left = corner.x % size.x;
    let right = (corner.x + 1) % size.x;
    let top = clamp(corner.y, 0, size.y - 1);
    let bottom = min(top + 1, size.y - 1);
    let upper = mix(textureLoad(cover_texture, vec2<i32>(left, top), 0).y,
        textureLoad(cover_texture, vec2<i32>(right, top), 0).y, part.x);
    let lower = mix(textureLoad(cover_texture, vec2<i32>(left, bottom), 0).y,
        textureLoad(cover_texture, vec2<i32>(right, bottom), 0).y, part.x);
    return mix(upper, lower, part.y) * HIGHEST_GROUND;
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let ring = f32(input.index / (SEGMENTS + 1u)) / RINGS;
    let turn = f32(input.index % (SEGMENTS + 1u) % SEGMENTS) / f32(SEGMENTS) * 2.0 * PI;
    let angle = input.farthest_angle * pow(ring, input.ring_power);
    let outward = input.east * cos(turn) + input.north * sin(turn);
    let direction = input.up * cos(angle) + outward * sin(angle);
    let flatten = vec3<f32>(1.0, 1.0, FLATNESS);
    let lift = ground_lift(direction * EQUATORIAL_RADIUS * flatten) * globals.exaggeration;
    let ring_step = input.farthest_angle * input.ring_power * pow(max(ring, 0.0001), 1.0 - 1.0 / input.ring_power) / RINGS;
    let segment_step = sin(angle) * 2.0 * PI / f32(SEGMENTS);
    let sag = EQUATORIAL_RADIUS * (ring_step * ring_step + segment_step * segment_step) / 8.0;
    let height = CLOUD_HEIGHT + lift + sag;
    let radius = EQUATORIAL_RADIUS + height;
    let half_sine = sin(angle * 0.5);
    let vertical = height - input.height - 2.0 * radius * half_sine * half_sine;
    var output: VertexOutput;
    output.relative = (input.up * vertical + outward * radius * sin(angle)) * flatten;
    output.clip = globals.view_projection * vec4<f32>(output.relative, 1.0);
    output.eye = input.eye;
    output.pattern_origin = input.pattern_origin;
    output.detail = input.detail;
    output.shrink = input.shrink;
    output.hidden_side = input.hidden_side;
    return output;
}

fn sum_quantile(first: f32, second: f32, second_weight: f32) -> f32 {
    let sum = mix(first, second, second_weight);
    let small = max(min(second_weight, 1.0 - second_weight), 0.001);
    let large = 1.0 - small;
    let low = sum * sum / (2.0 * small * large);
    let high = 1.0 - (1.0 - sum) * (1.0 - sum) / (2.0 * small * large);
    let middle = (sum - small * 0.5) / large;
    return select(select(middle, high, sum > large), low, sum < small);
}

fn pattern(plane: vec2<f32>, period: f32, footprint: f32) -> vec2<f32> {
    let level = log2(max(footprint * PATTERN_TEXELS / period, 1.0));
    return textureSampleLevel(pattern_texture, cloud_sampler, plane / period, level).xy;
}

fn cloud_pattern(plane: vec2<f32>, footprint: f32, detail: f32) -> f32 {
    let puff_weight = 0.62 * (1.0 - smoothstep(250.0, 900.0, footprint));
    let wide = pattern(plane.yx + vec2<f32>(7300.0, 21100.0), WIDE_PERIOD, footprint).x;
    var value = wide;
    if puff_weight > 0.01 {
        let puffs = pattern(plane, PUFF_PERIOD, footprint).x;
        value = sum_quantile(wide, puffs, puff_weight);
    }
    let wisp_weight = 0.20 * detail * (1.0 - smoothstep(40.0, 160.0, footprint));
    if wisp_weight > 0.004 {
        value += (pattern(plane, WISP_PERIOD, footprint).y - 0.5) * wisp_weight;
    }
    return value;
}

fn projected_pattern(position: vec3<f32>, up: vec3<f32>, footprint: f32, detail: f32) -> f32 {
    var weight = pow(abs(up), vec3<f32>(24.0));
    weight = weight / (weight.x + weight.y + weight.z);
    weight = select(weight, vec3<f32>(0.0), weight < vec3<f32>(0.04));
    var value = 0.0;
    if weight.x > 0.0 {
        value += weight.x * cloud_pattern(position.yz, footprint, detail);
    }
    if weight.y > 0.0 {
        value += weight.y * cloud_pattern(position.xz, footprint, detail);
    }
    if weight.z > 0.0 {
        value += weight.z * cloud_pattern(position.xy, footprint, detail);
    }
    return value / (weight.x + weight.y + weight.z);
}

fn is_hidden_side(input: VertexOutput) -> bool {
    let slope = dot(input.relative, (input.eye + input.relative) * INVERSE_RADII_SQUARED);
    return slope * input.hidden_side > 0.0;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    if is_hidden_side(input) {
        return vec4<f32>(0.0);
    }
    let image_size = vec2<f32>(textureDimensions(cloud_image));
    let texel = clamp(input.clip.xy / input.shrink, vec2<f32>(0.5), image_size - 0.5);
    let color = textureSampleLevel(cloud_image, cloud_sampler, texel / image_size, 0.0);
    if color.a < 0.004 {
        discard;
    }
    return color;
}

@fragment
fn fragment_image(input: VertexOutput) -> @location(0) vec4<f32> {
    if is_hidden_side(input) {
        discard;
    }
    let distance = length(input.relative);
    let ray = input.relative / distance;
    let position = input.eye + input.relative;
    let up = normalize(position * INVERSE_RADII_SQUARED);
    let slope = dot(ray, up);
    let cover_size = vec2<f32>(textureDimensions(cover_texture));
    let cover = textureSampleLevel(cover_texture, cloud_sampler, cover_coordinates(position) / cover_size, 0.0).x;
    let air_fade = exp(-distance * globals.haze_density * 4.0);
    let edge_on = smoothstep(0.002, mix(0.10, 0.012, globals.sky), abs(slope));
    let presence = air_fade * edge_on * smoothstep(30.0, 500.0, distance);
    if cover < 0.004 || presence < 0.004 {
        return vec4<f32>(0.0);
    }

    let footprint = input.shrink * 0.7 * distance / globals.pixels_per_radian / sqrt(max(abs(slope), 0.02));
    let point = input.pattern_origin + input.relative;
    let far = smoothstep(1000.0, 4000.0, footprint);
    let threshold = mix(1.0 + EDGE * 0.5, -EDGE * 0.5, cover);
    var value = 0.5;
    var relief = 0.0;
    if far < 1.0 {
        value = projected_pattern(point, up, footprint, input.detail);
        if input.detail > 0.0 && input.hidden_side > 0.0 {
            let toward_sun = globals.sun_direction - up * dot(up, globals.sun_direction);
            let step = max(260.0, footprint * 2.0);
            let shifted = projected_pattern(point + toward_sun * step, up, max(footprint, 60.0), 0.0);
            relief = (value - shifted) * input.detail * (1.0 - far);
        }
    }
    let shape = smoothstep(-EDGE * 0.5, EDGE * 0.5, value - threshold);
    let depth = clamp((value - threshold) / 0.55, 0.0, 1.0);
    let thickness = mix(depth, cover * 0.6, far);
    let alpha = mix(shape * (0.78 + 0.20 * smoothstep(0.0, 0.25, depth)), cover * 0.92, far);

    let from_below = smoothstep(-0.01, 0.01, slope);
    var day = 1.0;
    var direct_color = vec3<f32>(1.0, 0.98, 0.95);
    var sun_level = 1.0;
    var glow = 0.0;
    var night = vec3<f32>(0.0);
    if globals.uses_real_sun > 0.5 {
        let sun_elevation = dot(up, globals.sun_direction);
        day = smoothstep(-0.16, 0.12, sun_elevation);
        sun_level = smoothstep(-0.09, 0.10, sun_elevation);
        direct_color = mix(vec3<f32>(1.0, 0.40, 0.16), direct_color, smoothstep(0.0, 0.32, sun_elevation));
        glow = pow(max(dot(ray, globals.sun_direction), 0.0), 20.0);
        let moonlight = globals.moon_light * smoothstep(0.0, 0.4, dot(up, globals.moon_direction));
        let moon_glow = pow(max(dot(ray, globals.moon_direction), 0.0), 60.0) * (1.0 - 0.7 * thickness);
        night = mix(vec3<f32>(0.030, 0.038, 0.058), vec3<f32>(0.009, 0.011, 0.017), from_below)
            + vec3<f32>(0.040, 0.046, 0.060) * moonlight * (1.0 + 4.0 * moon_glow);
    }
    let ambient = vec3<f32>(0.24, 0.30, 0.40) * day;
    let top = clamp(0.62 + relief * 1.6, 0.25, 0.80);
    let base = mix(0.72, 0.20, thickness) + clamp(relief * 0.5, -0.12, 0.12);
    let direct = direct_color * sun_level * (mix(top, base, from_below) + glow * 0.55 * (1.0 - thickness));
    let color = ambient + direct + night * (1.0 - day) * mix(1.0, 0.75, thickness);
    let amount = alpha * presence;
    return vec4<f32>(with_haze(color, distance) * amount, amount);
}
