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
    @location(10) look: u32,
    @builtin(vertex_index) index: u32,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) @interpolate(flat) up: vec3<f32>,
    @location(2) @interpolate(flat) surface: i32,
    @location(3) lateral: f32,
    @location(4) along: f32,
    @location(5) clearance: vec2<f32>,
    @location(6) @interpolate(flat) half_width: f32,
    @location(7) @interpolate(flat) paint: u32,
    @location(8) left: vec3<f32>,
    @location(9) @interpolate(flat) look: u32,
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
const RED_FADE_FROM_M: f32 = 900.0;
const RED_GONE_AT_M: f32 = 1300.0;
const THINNEST_LINE_PIXELS: f32 = 0.45;
const WHITE_PAINT: vec3<f32> = vec3<f32>(0.62, 0.62, 0.60);
const YELLOW_PAINT: vec3<f32> = vec3<f32>(0.70, 0.45, 0.03);
const RED_PAINT: vec3<f32> = vec3<f32>(0.34, 0.052, 0.038);
const CYCLE_WIDTH_M: f32 = 1.5;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let height = input.packed.z * input.height_reach * globals.exaggeration;
    let lift = LIFT_M + LIFT_BY_CLASS_M * input.shape.w;
    let middle = input.tile_offset
        + (input.tile_east * input.packed.x + input.tile_north * input.packed.y + up * (height + lift));
    var narrowest = NARROWEST_HALF_PIXELS * length(middle) / globals.pixels_per_radian;
    let surface = i32(round(input.shape.z * 127.0));
    if surface == SIDEWALK {
        narrowest = 0.0;
    }
    let half_width = max(input.packed.w * WIDEST_HALF_WIDTH_M, narrowest);
    let side = (normalize(input.tile_east) * input.shape.x + normalize(input.tile_north) * input.shape.y)
        * LONGEST_SIDE;
    let position = middle + side * half_width;
    let is_right = (input.index & 1u) == 1u;
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.clip.z *= 1.0 + SURFACE_BIAS_PIXELS / globals.pixels_per_radian;
    output.view_position = position;
    output.up = up;
    output.surface = surface;
    output.half_width = input.packed.w * WIDEST_HALF_WIDTH_M;
    output.lateral = output.half_width * select(1.0, -1.0, is_right);
    output.left = side * select(1.0, -1.0, is_right);
    output.along = input.along;
    output.clearance = vec2<f32>(input.clearance) * CLEARANCE_UNIT_M;
    output.paint = input.paint;
    output.look = input.look;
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

fn cycle_insets(look: u32) -> vec2<f32> {
    return vec2<f32>(f32((look >> 2u) & 1u), f32((look >> 3u) & 1u)) * CYCLE_WIDTH_M;
}

struct Marks {
    white: f32,
    yellow: f32,
}

fn lane_marks(input: VertexOutput, insets: vec2<f32>, pixel: vec2<f32>) -> Marks {
    let forward = i32(input.paint & 7u);
    let backward = i32((input.paint >> 3u) & 7u);
    let is_oneway = (input.paint & 64u) != 0u;
    let is_fast = (input.paint & 128u) != 0u;
    let lanes = forward + backward;
    let from_left = input.half_width - input.lateral - insets.x;
    let lane_width = (2.0 * input.half_width - insets.x - insets.y) / f32(max(lanes, 1));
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
    return Marks(white, yellow);
}

fn cycle_paint(input: VertexOutput, insets: vec2<f32>, pixel: vec2<f32>) -> vec2<f32> {
    var red = 0.0;
    var border = 0.0;
    for (var side = 0; side < 2; side++) {
        if insets[side] > 0.0 {
            let from_edge = input.half_width - input.lateral * select(1.0, -1.0, side == 1);
            red = max(red, covered(from_edge, 0.12, CYCLE_WIDTH_M - 0.1, pixel.x));
            border = max(border, line_cover(from_edge - CYCLE_WIDTH_M + 0.04, 0.12, pixel.x));
        }
    }
    return vec2<f32>(red, border);
}

fn marked(input: VertexOutput, found: Floor, road: Road, wear: f32, distance: f32) -> Floor {
    var floor_now = found;
    let insets = cycle_insets(input.look);
    let clearance = min(input.clearance.x, input.clearance.y);
    let clear = clamp(clearance / road.pixel.y + 0.5, 0.0, 1.0);
    let scuffed = smoothstep(0.35, 0.75, noise(road.at * vec2<f32>(6.0, 1.9), road.seed + 111u));
    let worn = 1.0 - (0.06 + 0.16 * wear) * scuffed;
    if (insets.x > 0.0 || insets.y > 0.0) && distance < RED_GONE_AT_M {
        let shown = (1.0 - smoothstep(RED_FADE_FROM_M, RED_GONE_AT_M, distance)) * clear * worn;
        let cover = cycle_paint(input, insets, road.pixel);
        let grain = clamp(dot(floor_now.color, vec3<f32>(0.333)) / 0.115, 0.65, 1.35);
        floor_now.color = mix(floor_now.color, RED_PAINT * grain, cover.x * shown * 0.94);
        floor_now.color = mix(floor_now.color, WHITE_PAINT, cover.y * shown);
    }
    if input.paint != 0u && distance < MARKS_GONE_AT_M {
        let shown = (1.0 - smoothstep(MARKS_FADE_FROM_M, MARKS_GONE_AT_M, distance)) * clear * worn;
        let marks = lane_marks(input, insets, road.pixel);
        floor_now.color = mix(floor_now.color, WHITE_PAINT, marks.white * shown);
        floor_now.color = mix(floor_now.color, YELLOW_PAINT, marks.yellow * shown);
    }
    return floor_now;
}

fn lit(input: VertexOutput, found: Floor, distance: f32) -> vec3<f32> {
    let left = normalize(input.left);
    let forward = cross(left, input.up);
    let normal = normalize(left * found.normal.x - forward * found.normal.y + input.up * max(found.normal.z, 0.2));
    var light = vec3<f32>(1.15 * (0.7 + 0.3 * dot(normal, input.up)));
    var shine = vec3<f32>(0.0);
    let shade = cast_shadow(input.view_position, input.up);
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(input.up, globals.sun_direction);
        let day = smoothstep(-0.10, 0.10, elevation);
        let facing = clamp(dot(normal, globals.sun_direction) / max(elevation, 0.2), 0.0, 1.8)
            * min(max(elevation, 0.0) / 0.2 + 0.15, 1.0);
        let level = 0.32 + 1.05 * pow(max(elevation, 0.0), 0.6) * facing;
        let warmth = mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        light = mix(vec3<f32>(0.065, 0.085, 0.16), level * warmth, day);
        let halfway = normalize(globals.sun_direction - input.view_position / max(distance, 0.01));
        let glint = pow(max(dot(normal, halfway), 0.0), mix(12.0, 90.0, found.gloss));
        let grazing = 1.0 - abs(dot(input.view_position / max(distance, 0.01), input.up));
        shine = warmth * glint * found.gloss * (0.08 + 0.9 * pow(grazing, 4.0))
            * smoothstep(0.0, 0.08, elevation);
    }
    return (found.color * light + shine) * shade;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let at = vec2<f32>(input.lateral, input.along);
    var road: Road;
    road.at = at;
    road.ddx = dpdx(at);
    road.ddy = dpdy(at);
    road.pixel = max(vec2<f32>(fwidth(input.lateral), fwidth(input.along)), vec2<f32>(0.001));
    road.half_width = input.half_width;
    road.seed = input.look >> 8u;
    let distance = length(input.view_position);
    let material = input.surface;
    let wear = f32(input.look & 3u);
    let highway = (input.look & 32u) != 0u;
    let fine = street_detail.complete
        * (1.0 - smoothstep(0.65 * street_detail.distance_m, street_detail.distance_m, distance));
    var found = Floor(floor_tone(material), vec3<f32>(0.0, 0.0, 1.0), 0.0, 0.5);
    if fine > 0.0 {
        var detailed = floor_of(road, material, wear);
        let clearance = min(input.clearance.x, input.clearance.y);
        if material == EARTH || material == GRAVEL {
            detailed = loose_wear(road, detailed, material, wear);
        } else if material != SIDEWALK {
            let lanes = lanes_of(
                road,
                f32((input.paint & 7u) + ((input.paint >> 3u) & 7u)),
                cycle_insets(input.look),
            );
            detailed = paved_wear(road, lanes, detailed, material, wear, select(1000.0, clearance, input.paint != 0u), highway);
        }
        found.color = mix(found.color, detailed.color, fine);
        found.normal = mix(found.normal, detailed.normal, fine);
        found.gloss = detailed.gloss * fine;
    }
    found = marked(input, found, road, wear, distance);
    return vec4<f32>(with_haze(lit(input, found, distance), distance), 1.0);
}
