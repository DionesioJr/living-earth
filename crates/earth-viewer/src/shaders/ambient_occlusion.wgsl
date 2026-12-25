@group(1) @binding(0) var depth_texture: texture_depth_multisampled_2d;
@group(1) @binding(1) var half_texture: texture_2d<f32>;
@group(1) @binding(2) var<uniform> settings: vec4<f32>;

const PI: f32 = 3.14159265;
const HALF_PI: f32 = 1.57079633;
const RADIUS_PER_METRE_AWAY: f32 = 0.025;
const SMALLEST_RADIUS_M: f32 = 1.5;
const LARGEST_RADIUS_M: f32 = 10.0;
const LARGEST_RADIUS_OF_SCREEN: f32 = 0.1;
const SMALLEST_RADIUS_PX: f32 = 3.0;
const FALLOFF_RANGE: f32 = 0.615;
const SAMPLE_DISTRIBUTION_POWER: f32 = 2.0;
const FINAL_VALUE_POWER: f32 = 2.2;
const FLAT_SURFACE_MARGIN: f32 = 1.03;
const SUNLIT_RELIEF: f32 = 0.6;
const DEPTH_TOLERANCE: f32 = 0.02;

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

fn view_depth(pixel: vec2<i32>) -> f32 {
    let limit = vec2<i32>(textureDimensions(depth_texture)) - 1;
    let depth = textureLoad(depth_texture, clamp(pixel, vec2<i32>(0), limit), 0);
    return globals.view_projection[3].z / max(depth, 1e-9);
}

fn view_position(pixel: vec2<i32>, depth: f32) -> vec3<f32> {
    let uv = (vec2<f32>(pixel) + 0.5) / vec2<f32>(textureDimensions(depth_texture));
    let tangent = vec2<f32>(globals.tan_half_width, globals.tan_half_height);
    return vec3<f32>((uv * 2.0 - 1.0) * vec2<f32>(1.0, -1.0) * tangent * depth, depth);
}

fn neighbour(pixel: vec2<i32>, center: vec3<f32>, depth: f32) -> vec3<f32> {
    return normalize(view_position(pixel, depth) - center);
}

fn view_normal(pixel: vec2<i32>, depth: f32) -> vec3<f32> {
    let left = view_depth(pixel + vec2<i32>(-1, 0));
    let right = view_depth(pixel + vec2<i32>(1, 0));
    let top = view_depth(pixel + vec2<i32>(0, -1));
    let bottom = view_depth(pixel + vec2<i32>(0, 1));
    var edges = vec4<f32>(left, right, top, bottom) - depth;
    let slope = vec2<f32>(edges.y - edges.x, edges.w - edges.z) * 0.5;
    let adjusted = edges + vec4<f32>(slope.x, -slope.x, slope.y, -slope.y);
    edges = min(abs(edges), abs(adjusted));
    let kept = saturate(vec4<f32>(1.25) - edges / (depth * 0.011));
    let accepted = saturate(kept.xzyw * kept.zywx + 0.01);
    let center = view_position(pixel, depth);
    let to_left = neighbour(pixel + vec2<i32>(-1, 0), center, left);
    let to_right = neighbour(pixel + vec2<i32>(1, 0), center, right);
    let to_top = neighbour(pixel + vec2<i32>(0, -1), center, top);
    let to_bottom = neighbour(pixel + vec2<i32>(0, 1), center, bottom);
    return normalize(
        accepted.x * cross(to_left, to_top)
            + accepted.y * cross(to_top, to_right)
            + accepted.z * cross(to_right, to_bottom)
            + accepted.w * cross(to_bottom, to_left),
    );
}

fn direct_light(normal: vec3<f32>) -> f32 {
    let world = globals.camera_right * normal.x
        + globals.camera_up * normal.y
        + globals.camera_forward * normal.z;
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(globals.local_up, globals.sun_direction);
        return saturate(dot(world, globals.sun_direction)) * smoothstep(-0.02, 0.05, elevation);
    }
    return saturate(dot(world, globals.relief_light));
}

fn visibility_at(pixel: vec2<i32>, depth: f32, noise: vec2<f32>) -> f32 {
    let height = f32(textureDimensions(depth_texture).y);
    let pixel_m = depth * 2.0 * globals.tan_half_height / height;
    let wanted_m = clamp(depth * RADIUS_PER_METRE_AWAY, SMALLEST_RADIUS_M, LARGEST_RADIUS_M);
    let radius_px = min(wanted_m / pixel_m, height * LARGEST_RADIUS_OF_SCREEN);
    if radius_px < SMALLEST_RADIUS_PX {
        return 1.0;
    }
    let radius = radius_px * pixel_m;
    let falloff_scale = -1.0 / (FALLOFF_RANGE * radius);
    let falloff_base = (1.0 - FALLOFF_RANGE) / FALLOFF_RANGE + 1.0;
    let normal = view_normal(pixel, depth);
    let center = view_position(pixel, depth * 0.9999);
    let toward_eye = normalize(-center);
    let slices = settings.x;
    let steps = settings.y;

    var visibility = 0.0;
    for (var index = 0.0; index < slices; index += 1.0) {
        let angle = (index + noise.x) / slices * PI;
        let direction = vec3<f32>(cos(angle), sin(angle), 0.0);
        let across = direction - dot(direction, toward_eye) * toward_eye;
        let axis = normalize(cross(across, toward_eye));
        let projected = normal - axis * dot(normal, axis);
        let projected_length = max(length(projected), 1e-4);
        let cos_normal = saturate(dot(projected, toward_eye) / projected_length);
        let n = sign(dot(across, projected)) * acos(cos_normal);
        let lowest = vec2<f32>(cos(n + HALF_PI), cos(n - HALF_PI));
        var horizon = lowest;
        for (var k = 0.0; k < steps; k += 1.0) {
            let jitter = fract(noise.y + (index + k * steps) * 0.6180339887);
            let along = pow((k + jitter) / steps, SAMPLE_DISTRIBUTION_POWER) + 1.3 / radius_px;
            let offset = vec2<i32>(round(vec2<f32>(direction.x, -direction.y) * along * radius_px));
            let first = pixel + offset;
            let second = pixel - offset;
            let to_first = view_position(first, view_depth(first)) - center;
            let to_second = view_position(second, view_depth(second)) - center;
            let distance = vec2<f32>(length(to_first), length(to_second));
            let weight = saturate(distance * falloff_scale + falloff_base);
            let found = vec2<f32>(dot(to_first, toward_eye), dot(to_second, toward_eye)) / distance;
            horizon = max(horizon, mix(lowest, found, weight));
        }
        let h = vec2<f32>(-acos(clamp(horizon.y, -1.0, 1.0)), acos(clamp(horizon.x, -1.0, 1.0)));
        let arc = (cos_normal + 2.0 * h * sin(n) - cos(2.0 * h - n)) * 0.25;
        visibility += mix(projected_length, 1.0, 0.05) * (arc.x + arc.y);
    }
    let seen = clamp(visibility / slices * FLAT_SURFACE_MARGIN, 0.03, 1.0);
    let open = pow(seen, FINAL_VALUE_POWER);
    return mix(open, 1.0, SUNLIT_RELIEF * direct_light(normal));
}

@fragment
fn occlusion_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let half_pixel = vec2<i32>(position.xy);
    let pixel = half_pixel * 2;
    let depth = view_depth(pixel);
    let fade_end = settings.z;
    if depth >= fade_end {
        return vec4<f32>(1.0, depth, 0.0, 0.0);
    }
    let cell = half_pixel % 4;
    let order = f32(cell.x * 4 + cell.y);
    let noise = vec2<f32>(fract(order * 0.3125 + 0.03125), fract(order * 0.6180339887));
    let strength = 1.0 - smoothstep(0.5 * fade_end, fade_end, depth);
    let visibility = mix(1.0, visibility_at(pixel, depth, noise), strength);
    return vec4<f32>(visibility, depth, 0.0, 0.0);
}

fn closeness(found: f32, depth: f32) -> f32 {
    return saturate(1.0 - abs(found - depth) / (depth * DEPTH_TOLERANCE));
}

@fragment
fn blur_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(position.xy);
    let limit = vec2<i32>(textureDimensions(half_texture)) - 1;
    let depth = textureLoad(half_texture, pixel, 0).y;
    var sum = 0.0;
    var total = 0.0;
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let found = textureLoad(half_texture, clamp(pixel + vec2<i32>(x, y), vec2<i32>(0), limit), 0);
            let weight = closeness(found.y, depth) + 1e-4;
            sum += found.x * weight;
            total += weight;
        }
    }
    return vec4<f32>(sum / total, depth, 0.0, 0.0);
}

@fragment
fn composite_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(position.xy);
    let depth = view_depth(pixel);
    if depth >= settings.z {
        discard;
    }
    let limit = vec2<i32>(textureDimensions(half_texture)) - 1;
    let base = pixel / 2;
    let part = vec2<f32>(pixel % 2) * 0.5;
    var sum = 0.0;
    var total = 0.0;
    for (var corner = 0; corner < 4; corner++) {
        let step = vec2<i32>(corner % 2, corner / 2);
        let found = textureLoad(half_texture, min(base + step, limit), 0);
        let side = mix(1.0 - part, part, vec2<f32>(step));
        let weight = side.x * side.y * closeness(found.y, depth) + 1e-5;
        sum += found.x * weight;
        total += weight;
    }
    return vec4<f32>(vec3<f32>(sum / total), 1.0);
}
