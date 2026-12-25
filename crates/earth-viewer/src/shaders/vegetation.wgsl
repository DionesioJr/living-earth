struct VertexInput {
    @location(0) shape: vec4<f32>,
    @location(1) packed: vec4<f32>,
    @location(2) traits: vec4<f32>,
    @location(3) tile_offset: vec3<f32>,
    @location(4) height_reach: f32,
    @location(5) tile_east: vec3<f32>,
    @location(6) tile_north: vec3<f32>,
    @location(7) tile_up: vec3<f32>,
    @location(8) ground_slope: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) color: vec3<f32>,
}

const HALF_TURN: f32 = 3.14159265;
const TALLEST_TREE_M: f32 = 64.0;
const WIDEST_CROWN_RADIUS_M: f32 = 32.0;
const CROWN_OVERLAP: f32 = 1.15;
const LEANING_NORMAL: f32 = 0.9;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let east = normalize(input.tile_east);
    let north = normalize(input.tile_north);
    let angle = input.packed.w * HALF_TURN;
    let turn = vec2<f32>(cos(angle), sin(angle));
    let around = vec2<f32>(
        input.shape.x * turn.x - input.shape.y * turn.y,
        input.shape.x * turn.y + input.shape.y * turn.x,
    );
    let is_crown = input.shape.w;
    let height = input.traits.x * TALLEST_TREE_M;
    let radius = input.traits.y * WIDEST_CROWN_RADIUS_M * CROWN_OVERLAP;
    let ground = input.packed.z * input.height_reach + dot(around, input.ground_slope.xy) * radius;
    let rise = (ground + input.shape.z * height) * globals.exaggeration;
    let position = input.tile_offset
        + input.tile_east * input.packed.x + input.tile_north * input.packed.y
        + (east * around.x + north * around.y) * radius + up * rise;

    let leaning = mix(0.0, (input.shape.z - 0.55) * 2.0, is_crown);
    let normal = normalize((east * around.x + north * around.y) * LEANING_NORMAL + up * (leaning + 0.12));
    let leaf = mix(
        mix(vec3<f32>(0.070, 0.135, 0.040), vec3<f32>(0.125, 0.190, 0.060), input.traits.w),
        mix(vec3<f32>(0.050, 0.115, 0.055), vec3<f32>(0.075, 0.150, 0.065), input.traits.w),
        input.traits.z,
    );
    let shade = mix(0.55, 1.0, input.shape.z);
    let tint = mix(vec3<f32>(0.16, 0.12, 0.085), leaf * shade, is_crown);

    var light = vec3<f32>(0.55 + 0.65 * max(dot(normal, globals.relief_light), 0.0));
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(up, globals.sun_direction);
        let day = smoothstep(-0.10, 0.10, elevation);
        let warmth = mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        let direct = max(dot(normal, globals.sun_direction), 0.0) * smoothstep(-0.02, 0.05, elevation);
        let sky_view = 0.75 + 0.25 * dot(normal, up);
        let sunlit = warmth * (0.45 * sky_view + 0.85 * direct);
        light = mix(vec3<f32>(0.065, 0.085, 0.16) * sky_view, sunlit, day);
    }

    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.view_position = position;
    output.color = tint * light;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(with_haze(input.color, length(input.view_position)), 1.0);
}
