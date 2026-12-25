struct VertexInput {
    @builtin(vertex_index) corner: u32,
    @location(1) packed: vec4<f32>,
    @location(2) traits: vec4<f32>,
    @location(3) tile_offset: vec3<f32>,
    @location(4) height_reach: f32,
    @location(5) tile_east: vec3<f32>,
    @location(6) tile_north: vec3<f32>,
    @location(7) tile_up: vec3<f32>,
    @location(12) fade: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) up: vec3<f32>,
    @location(3) @interpolate(flat) east: vec3<f32>,
    @location(4) @interpolate(flat) north: vec3<f32>,
    @location(5) @interpolate(flat) traits: vec4<f32>,
    @location(6) @interpolate(flat) shown: vec2<f32>,
    @location(7) @interpolate(flat) views: vec4<f32>,
}

const AZIMUTHS: f32 = 8.0;
const ELEVATIONS: vec3<f32> = vec3<f32>(0.09, 0.61, 1.31);

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let east = normalize(input.tile_east);
    let north = normalize(input.tile_north);
    let angle = input.packed.w * HALF_TURN;
    let turn = vec2<f32>(cos(angle), sin(angle));
    let height = input.traits.x * TALLEST_TREE_M;
    let radius = input.traits.y * WIDEST_CROWN_RADIUS_M * CROWN_OVERLAP;
    let foot = input.tile_offset
        + input.tile_east * input.packed.x + input.tile_north * input.packed.y
        + up * input.packed.z * input.height_reach * globals.exaggeration;
    let shown = faded(length(foot), input.fade);
    let center = foot + up * height * 0.5 * globals.exaggeration;
    let distance = max(length(center), 0.001);
    let toward = -center / distance;
    let level = clamp(dot(toward, up), -1.0, 1.0);
    let local = turned(vec3<f32>(dot(toward, east), dot(toward, north), level), vec2<f32>(turn.x, -turn.y));
    var azimuth = atan2(local.y, local.x) / (2.0 * HALF_TURN) * AZIMUTHS;
    azimuth = azimuth - AZIMUTHS * floor(azimuth / AZIMUTHS);
    let elevation = asin(level);
    var row = 0.0;
    if elevation > ELEVATIONS.y {
        row = 1.0 + clamp((elevation - ELEVATIONS.y) / (ELEVATIONS.z - ELEVATIONS.y), 0.0, 1.0);
    } else {
        row = clamp((elevation - ELEVATIONS.x) / (ELEVATIONS.y - ELEVATIONS.x), 0.0, 1.0);
    }
    var side = cross(up, toward);
    if length(side) < 0.001 {
        side = east;
    }
    side = normalize(side);
    let top = cross(toward, side);
    let tilt = max(level, 0.0);
    let half_width = BOUND * radius;
    let half_height = height * 0.5 * globals.exaggeration * sqrt(1.0 - tilt * tilt) + BOUND * radius * tilt;
    let corner = vec2<f32>(f32(input.corner & 1u), f32(input.corner >> 1u)) * 2.0 - 1.0;
    let nearer = min(radius * 0.8, distance * 0.3);
    let shrink = 1.0 - nearer / distance;
    let position = center + toward * nearer
        + (side * corner.x * half_width + top * corner.y * half_height) * shrink;
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    if shown.x <= 0.0 || shown.y >= 1.0 {
        output.clip = vec4<f32>(0.0);
    }
    output.view_position = position;
    output.uv = vec2<f32>(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5);
    output.up = up;
    output.east = east * turn.x + north * turn.y;
    output.north = north * turn.x - east * turn.y;
    let variant = u32(round(input.traits.w * 255.0)) % VARIANTS;
    let layer = u32(round(input.traits.z * 255.0)) * VARIANTS + variant;
    output.traits = vec4<f32>(f32(layer), input.traits.w, height, 0.0);
    output.shown = shown;
    output.views = vec4<f32>(floor(azimuth), fract(azimuth), floor(min(row, 1.999)), row - floor(min(row, 1.999)));
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let scale = vec2<f32>(1.0 / AZIMUTHS, 1.0 / 3.0);
    let across = dpdx(input.uv) * scale * exp2(settings.mip_bias);
    let down = dpdy(input.uv) * scale * exp2(settings.mip_bias);
    let noise = screen_noise(input.clip.xy);
    if noise >= input.shown.x || noise < input.shown.y {
        discard;
    }
    var column = input.views.x;
    if screen_noise(input.clip.xy + vec2<f32>(37.0, 17.0)) < input.views.y {
        column = (column + 1.0) % AZIMUTHS;
    }
    var row = input.views.z;
    if screen_noise(input.clip.xy + vec2<f32>(11.0, 53.0)) < input.views.w {
        row += 1.0;
    }
    let inside = clamp(input.uv, vec2<f32>(0.01), vec2<f32>(0.99));
    let uv = (vec2<f32>(column, row) + inside) * scale;
    let layer = i32(input.traits.x);
    let color = textureSampleGrad(impostor_color, leaf_sampler, uv, layer, across, down);
    let surface = textureSampleGrad(impostor_normal, leaf_sampler, uv, layer, across, down);
    let size = vec2<f32>(textureDimensions(impostor_color));
    let texels = max(length(across * size), length(down * size));
    let boosted = color.a * (1.0 + 0.3 * clamp(log2(max(texels, 1.0)), 0.0, 3.0));
    let coverage = clamp((boosted - 0.45) * 2.5 + 0.5, 0.0, 1.0);
    if coverage < 0.05 {
        discard;
    }
    let weight = max(color.a, 0.004);
    let albedo = color.rgb / weight * crown_tint(input.traits.y);
    let packed = surface.rgb / weight * 2.0 - 1.0;
    let up = normalize(input.up);
    let normal = normalize(input.east * packed.x + input.north * packed.y + up * packed.z);
    let shade = clamp(surface.a / weight, 0.0, 1.0);
    let lighting = lit(input.view_position, normal, up, albedo, shade, 1.0, input.traits.z);
    return vec4<f32>(with_haze(lighting, length(input.view_position)), coverage);
}
