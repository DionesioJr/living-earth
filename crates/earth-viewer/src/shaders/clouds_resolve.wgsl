struct Resolve {
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    before_right: vec4<f32>,
    before_up: vec4<f32>,
    before_forward: vec4<f32>,
    moved: vec4<f32>,
    state: vec4<f32>,
}

@group(0) @binding(0) var<uniform> resolve: Resolve;
@group(0) @binding(1) var marched_color: texture_2d<f32>;
@group(0) @binding(2) var marched_distance: texture_2d<f32>;
@group(0) @binding(3) var history: texture_2d<f32>;
@group(0) @binding(4) var history_sampler: sampler;

const RESTARTED: f32 = 0.0;
const STILL: f32 = 1.0;
const SAMPLES_KEPT: f32 = 15.0;
const MOVING_FRESH: f32 = 0.35;
const MOVING_STALE: f32 = 0.03;

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn ray_of(uv: vec2<f32>) -> vec3<f32> {
    let screen = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    return normalize(
        resolve.forward.xyz
            + resolve.right.xyz * screen.x * resolve.right.w
            + resolve.up.xyz * screen.y * resolve.up.w,
    );
}

fn seen_before(point: vec3<f32>) -> vec3<f32> {
    let depth = dot(point, resolve.before_forward.xyz);
    let x = dot(point, resolve.before_right.xyz) / (depth * resolve.before_right.w);
    let y = dot(point, resolve.before_up.xyz) / (depth * resolve.before_up.w);
    return vec3<f32>(0.5 + 0.5 * x, 0.5 - 0.5 * y, depth);
}

@fragment
fn fragment_main(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let own = vec2<u32>(pixel.xy);
    let image = vec2<f32>(textureDimensions(history));
    let limit = vec2<i32>(textureDimensions(marched_color)) - 1;
    let offset = vec2<u32>(resolve.state.xy);
    let position = (vec2<f32>(own) - vec2<f32>(offset)) * 0.5;
    let base = vec2<i32>(floor(position));
    let part = position - floor(position);
    var current = vec4<f32>(0.0);
    var lowest = vec4<f32>(1.0e9);
    var highest = vec4<f32>(-1.0e9);
    var distance = 1.0e7;
    for (var row = -1; row <= 2; row += 1) {
        for (var column = -1; column <= 2; column += 1) {
            let texel = clamp(base + vec2<i32>(column, row), vec2<i32>(0), limit);
            let color = textureLoad(marched_color, texel, 0);
            lowest = min(lowest, color);
            highest = max(highest, color);
            if (column == 0 || column == 1) && (row == 0 || row == 1) {
                let weight = select(1.0 - part.x, part.x, column == 1) * select(1.0 - part.y, part.y, row == 1);
                current += color * weight;
                distance = min(distance, textureLoad(marched_distance, texel, 0).x);
            }
        }
    }
    let fresh = all(own % 2u == offset);
    let frames = resolve.state.z;
    if fresh {
        let texel = min(vec2<i32>(own / 2u), limit);
        current = textureLoad(marched_color, texel, 0);
        distance = textureLoad(marched_distance, texel, 0).x;
    }
    if resolve.state.w == RESTARTED {
        return current;
    }
    if resolve.state.w == STILL {
        let kept = textureLoad(history, own, 0);
        if !fresh {
            return kept;
        }
        return mix(kept, current, 1.0 / (min(floor(frames / 4.0), SAMPLES_KEPT) + 1.0));
    }
    let uv = (vec2<f32>(own) + 0.5) / image;
    let past = seen_before(ray_of(uv) * distance + resolve.moved.xyz);
    if past.z <= 0.0 || any(past.xy < vec2<f32>(0.0)) || any(past.xy > vec2<f32>(1.0)) {
        return current;
    }
    let kept = clamp(textureSampleLevel(history, history_sampler, past.xy, 0.0), lowest, highest);
    return mix(kept, current, select(MOVING_STALE, MOVING_FRESH, fresh));
}
