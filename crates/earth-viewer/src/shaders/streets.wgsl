struct VertexInput {
    @location(0) packed: vec4<f32>,
    @location(1) shape: vec4<f32>,
    @location(2) along: f32,
    @location(3) clearance: vec2<i32>,
    @location(4) paint: u32,
    @location(5) tile_offset: vec3<f32>,
    @location(6) height_reach: f32,
    @location(7) tile_east: vec3<f32>,
    @location(8) tile_north: vec3<f32>,
    @location(9) tile_up: vec3<f32>,
    @builtin(vertex_index) index: u32,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) @interpolate(flat) up: vec3<f32>,
    @location(2) @interpolate(flat) surface: f32,
    @location(3) lateral: f32,
    @location(4) along: f32,
    @location(5) clearance: vec2<f32>,
    @location(6) @interpolate(flat) half_width: f32,
    @location(7) @interpolate(flat) paint: u32,
}

const WIDEST_HALF_WIDTH_M: f32 = 32.0;
const LONGEST_SIDE: f32 = 2.0;
const NARROWEST_HALF_PIXELS: f32 = 0.6;
const LIFT_M: f32 = 0.35;
const LIFT_BY_CLASS_M: f32 = 0.35;
const SURFACE_BIAS_PIXELS: f32 = 2.0;
const CLEARANCE_UNIT_M: f32 = 0.1;
const MARKS_FADE_FROM_M: f32 = 350.0;
const MARKS_GONE_AT_M: f32 = 500.0;
const THINNEST_LINE_PIXELS: f32 = 0.45;
const WHITE_PAINT: vec3<f32> = vec3<f32>(0.62, 0.62, 0.60);
const YELLOW_PAINT: vec3<f32> = vec3<f32>(0.70, 0.45, 0.03);

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let height = input.packed.z * input.height_reach * globals.exaggeration;
    let lift = LIFT_M + LIFT_BY_CLASS_M * input.shape.w;
    let middle = input.tile_offset
        + (input.tile_east * input.packed.x + input.tile_north * input.packed.y + up * (height + lift));
    var narrowest = NARROWEST_HALF_PIXELS * length(middle) / globals.pixels_per_radian;
    if input.shape.z < -0.25 {
        narrowest = 0.0;
    }
    let half_width = max(input.packed.w * WIDEST_HALF_WIDTH_M, narrowest);
    let side = (normalize(input.tile_east) * input.shape.x + normalize(input.tile_north) * input.shape.y)
        * LONGEST_SIDE;
    let position = middle + side * half_width;
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.clip.z *= 1.0 + SURFACE_BIAS_PIXELS / globals.pixels_per_radian;
    output.view_position = position;
    output.up = up;
    output.surface = input.shape.z;
    output.half_width = input.packed.w * WIDEST_HALF_WIDTH_M;
    output.lateral = output.half_width * select(1.0, -1.0, (input.index & 1u) == 1u);
    output.along = input.along;
    output.clearance = vec2<f32>(input.clearance) * CLEARANCE_UNIT_M;
    output.paint = input.paint;
    return output;
}

fn covered(position: f32, low: f32, high: f32, pixel: f32) -> f32 {
    let overlap = min(position + 0.5 * pixel, high) - max(position - 0.5 * pixel, low);
    return clamp(overlap / pixel, 0.0, 1.0);
}

fn line_cover(offset: f32, width: f32, pixel: f32) -> f32 {
    let half = 0.5 * max(width, THINNEST_LINE_PIXELS * pixel);
    return covered(offset, -half, half, pixel);
}

fn painted_before(along: f32, dash: f32, period: f32) -> f32 {
    let whole = floor(along / period);
    return whole * dash + min(along - whole * period, dash);
}

fn dash_cover(along: f32, dash: f32, period: f32, pixel: f32) -> f32 {
    let end = painted_before(along + 0.5 * pixel, dash, period);
    return clamp((end - painted_before(along - 0.5 * pixel, dash, period)) / pixel, 0.0, 1.0);
}

fn side_head(across: f32, along: f32, reach: f32, at: f32, pixel: vec2<f32>) -> f32 {
    let spread = 0.6 * clamp((reach + 0.5 - across) / 0.5, 0.0, 1.0);
    return covered(across, reach, reach + 0.5, pixel.x)
        * covered(along - at, -spread, spread, pixel.y);
}

fn arrow_cover(across: f32, along: f32, stretch: f32, turns: u32, pixel: vec2<f32>) -> f32 {
    let y = along / stretch;
    let fine = vec2<f32>(pixel.x, pixel.y / stretch);
    let goes_on = (turns & 1u) != 0u;
    let shaft_end = select(0.5, 1.0, goes_on);
    let shaft_half = mix(0.075, 0.15, clamp((y + 2.5) / 3.5, 0.0, 1.0));
    var cover = covered(across, -shaft_half, shaft_half, fine.x)
        * covered(y, -2.5, shaft_end, fine.y);
    if goes_on {
        let head_half = 0.375 * clamp((2.5 - y) / 1.5, 0.0, 1.0);
        cover = max(cover, covered(across, -head_half, head_half, fine.x) * covered(y, 1.0, 2.5, fine.y));
    }
    for (var side = 0u; side < 2u; side++) {
        if (turns & (2u << side)) != 0u {
            let out = across * select(-1.0, 1.0, side == 1u);
            let bar = covered(out, 0.0, 0.45, fine.x) * covered(y, 0.2, 0.5, fine.y);
            cover = max(cover, max(bar, side_head(out, y, 0.45, 0.35, fine)));
        }
    }
    if (turns & 8u) != 0u {
        let bar = covered(across, -0.75, 0.0, fine.x) * covered(y, 0.2, 0.5, fine.y);
        let back = covered(across, -0.75, -0.55, fine.x) * covered(y, -0.5, 0.2, fine.y);
        let head_half = 0.35 * clamp((y + 1.3) / 0.8, 0.0, 1.0);
        let head = covered(across + 0.65, -head_half, head_half, fine.x)
            * covered(y, -1.3, -0.5, fine.y);
        cover = max(cover, max(bar, max(back, head)));
    }
    return cover;
}

fn painted(input: VertexOutput, base: vec3<f32>, pixel: vec2<f32>) -> vec3<f32> {
    let forward = i32(input.paint & 7u);
    let backward = i32((input.paint >> 3u) & 7u);
    let is_oneway = (input.paint & 64u) != 0u;
    let is_fast = (input.paint & 128u) != 0u;
    let lanes = forward + backward;
    let from_left = input.half_width - input.lateral;
    let lane_width = 2.0 * input.half_width / f32(max(lanes, 1));
    let clearance = min(input.clearance.x, input.clearance.y);
    let clear = clamp(clearance / pixel.y + 0.5, 0.0, 1.0);
    let width = select(0.10, 0.15, is_fast);
    var white = 0.0;
    var yellow = 0.0;
    let nearest = i32(round(from_left / lane_width));
    if nearest > 0 && nearest < lanes && nearest != backward {
        let dash = select(2.0, 3.0, is_fast);
        let period = select(6.0, 12.0, is_fast);
        white = line_cover(from_left - f32(nearest) * lane_width, width, pixel.x)
            * dash_cover(input.along, dash, period, pixel.y);
    }
    if backward > 0 {
        var offset = from_left - f32(backward) * lane_width;
        if lanes > 2 {
            offset = abs(offset) - width;
        }
        yellow = line_cover(offset, width, pixel.x);
    }
    if is_oneway {
        let spacing = select(30.0, 50.0, is_fast);
        let stretch = select(1.0, 1.5, is_fast);
        let half_length = 2.5 * stretch;
        let along = input.along - (floor(input.along / spacing) + 0.5) * spacing;
        let fits = input.clearance.x - along >= half_length
            && input.clearance.y + along >= half_length;
        if fits {
            let lane = clamp(i32(floor(from_left / lane_width)), 0, max(lanes, 1) - 1);
            let across = from_left - (f32(lane) + 0.5) * lane_width;
            var turns = 0u;
            if lane < 4 {
                turns = (input.paint >> (9u + 4u * u32(lane))) & 15u;
            }
            if turns != 0u {
                white = max(white, arrow_cover(across, along, stretch, turns, pixel));
            }
        }
    }
    let marked = mix(base, WHITE_PAINT, white * clear);
    return mix(marked, YELLOW_PAINT, yellow * clear);
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var tint = vec3<f32>(0.115, 0.118, 0.125);
    let pixel = max(vec2<f32>(fwidth(input.lateral), fwidth(input.along)), vec2<f32>(0.001));
    if input.surface < -0.25 {
        tint = vec3<f32>(0.36, 0.35, 0.33);
    } else if input.surface > 0.75 {
        tint = vec3<f32>(0.30, 0.22, 0.13);
    } else if input.surface > 0.25 {
        tint = vec3<f32>(0.30, 0.29, 0.27);
    }
    tint *= pavement_grain(input.view_position, input.surface);
    let distance = length(input.view_position);
    if input.paint != 0u && distance < MARKS_GONE_AT_M {
        let fade = 1.0 - smoothstep(MARKS_FADE_FROM_M, MARKS_GONE_AT_M, distance);
        tint = mix(tint, painted(input, tint, pixel), fade);
    }
    var light = vec3<f32>(1.15);
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(input.up, globals.sun_direction);
        let day = smoothstep(-0.10, 0.10, elevation);
        let level = 0.32 + 1.05 * pow(max(elevation, 0.0), 0.6);
        let warmth = mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        light = mix(vec3<f32>(0.065, 0.085, 0.16), level * warmth, day);
    }
    light *= cast_shadow(input.view_position, input.up);
    return vec4<f32>(with_haze(tint * light, distance), 1.0);
}
