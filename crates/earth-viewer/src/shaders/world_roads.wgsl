struct VertexInput {
    @location(0) start: vec3<f32>,
    @location(1) start_height: f32,
    @location(2) end: vec3<f32>,
    @location(3) end_height: f32,
    @location(4) kind: u32,
    @location(5) offset: vec3<f32>,
    @location(6) center: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) @interpolate(flat) up: vec3<f32>,
    @location(2) across: f32,
    @location(3) @interpolate(flat) half_width: f32,
    @location(4) @interpolate(flat) strength: f32,
    @location(5) @interpolate(flat) rank: u32,
}

const TOWARD_EYE: f32 = 0.004;
const LINE_LIFT_M: f32 = 3.0;
const RIBBONS_END_M: f32 = 9000.0;
const LOCAL_RIBBONS_END_M: f32 = 4000.0;
const REGION_RIBBONS_END_M: f32 = 22000.0;
const TOWN_LINES_END_M: f32 = 25000.0;
const TOWN: u32 = 1024u;
const EDGE_PIXELS: f32 = 0.5;

fn band(low: f32, high: f32, value: f32) -> f32 {
    return smoothstep(low, high, value);
}

fn strength_of(rank: u32, is_far: bool, away: f32) -> f32 {
    let height = max(globals.eye_height, 0.0);
    let far_share = band(150000.0, 320000.0, height);
    var strength = 1.0 - far_share;
    if is_far {
        strength = far_share;
        if rank == 2u {
            strength *= 1.0 - 0.8 * band(500000.0, 4000000.0, height);
        }
        if rank == 1u {
            strength *= 1.0 - 0.6 * band(1500000.0, 8000000.0, height);
        }
        return strength * 0.85;
    }
    strength *= band(REGION_RIBBONS_END_M * 0.82, REGION_RIBBONS_END_M, away);
    strength *= band(700.0, 2500.0, height);
    if rank == 3u {
        strength *= 1.0 - band(60000.0, 160000.0, away);
    }
    if rank == 2u {
        strength *= 1.0 - band(200000.0, 380000.0, away);
    }
    return strength;
}

fn town_strength(rank: u32, away: f32) -> f32 {
    let begins = select(RIBBONS_END_M, LOCAL_RIBBONS_END_M, rank > 4u);
    let fades_from = select(REGION_RIBBONS_END_M * 0.82, TOWN_LINES_END_M * 0.55, rank > 3u);
    let ends = select(REGION_RIBBONS_END_M, TOWN_LINES_END_M, rank > 3u);
    return band(begins * 0.82, begins, away)
        * (1.0 - band(fades_from, ends, away))
        * band(700.0, 2500.0, max(globals.eye_height, 0.0));
}

fn raised(point: vec3<f32>, height: f32, up: vec3<f32>) -> vec3<f32> {
    let position = point + up * (height * globals.exaggeration + LINE_LIFT_M);
    return position * (1.0 - TOWARD_EYE);
}

@vertex
fn vertex_main(@builtin(vertex_index) index: u32, input: VertexInput) -> VertexOutput {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    var widths = array<f32, 6>(2.1, 1.8, 1.5, 1.1, 1.0, 0.8);
    let corner = corners[index];
    let rank = min(input.kind & 255u, 5u);
    let is_far = (input.kind & 256u) != 0u;
    let start = input.offset + input.start;
    let end = input.offset + input.end;
    let up = surface_up(input.center, input.start);
    let start_at = raised(start, input.start_height, up);
    let end_at = raised(end, input.end_height, up);
    let away = length(start_at);
    var output: VertexOutput;
    let start_clip = globals.view_projection * vec4<f32>(start_at, 1.0);
    let end_clip = globals.view_projection * vec4<f32>(end_at, 1.0);
    var strength = 0.0;
    if (input.kind & TOWN) != 0u {
        strength = town_strength(rank, away);
    } else {
        strength = strength_of(rank, is_far, away);
    }
    let is_beyond = dot(up, -start_at) < -0.003 * away;
    if strength <= 0.0 || is_beyond || start_clip.w <= 0.0 || end_clip.w <= 0.0 {
        output.clip = vec4<f32>(0.0, 0.0, 0.0, 0.0);
        return output;
    }
    let pixels = vec2<f32>(globals.tan_half_width, globals.tan_half_height) * globals.pixels_per_radian;
    let along = (end_clip.xy / end_clip.w - start_clip.xy / start_clip.w) * pixels;
    let length_px = length(along);
    var direction = vec2<f32>(1.0, 0.0);
    if length_px > 0.001 {
        direction = along / length_px;
    }
    let half_width = 0.5 * widths[rank];
    let reach = half_width + EDGE_PIXELS;
    let normal = vec2<f32>(-direction.y, direction.x);
    let shift = normal * corner.y * reach + direction * (2.0 * corner.x - 1.0) * half_width * 0.6;
    var clip = mix(start_clip, end_clip, corner.x);
    clip = vec4<f32>(clip.xy + shift / pixels * clip.w, clip.zw);
    output.clip = clip;
    output.view_position = mix(start_at, end_at, corner.x);
    output.up = up;
    output.across = corner.y * reach;
    output.half_width = half_width;
    output.strength = strength * clamp(length_px * 0.7 + 0.25, 0.25, 1.0);
    output.rank = rank;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var albedo = array<vec3<f32>, 6>(
        vec3<f32>(0.75, 0.26, 0.04),
        vec3<f32>(0.75, 0.40, 0.06),
        vec3<f32>(0.70, 0.55, 0.16),
        vec3<f32>(0.55, 0.53, 0.47),
        vec3<f32>(0.115, 0.115, 0.120),
        vec3<f32>(0.125, 0.125, 0.128),
    );
    let cover = clamp(input.half_width + EDGE_PIXELS - abs(input.across), 0.0, 1.0);
    let alpha = cover * input.strength * 0.85;
    if alpha <= 0.002 {
        discard;
    }
    let radiance = albedo[input.rank] * surface_light(input.up, input.up, sun_visibility(input.view_position, input.up));
    return vec4<f32>(finish(radiance, input.view_position) * alpha, alpha);
}
