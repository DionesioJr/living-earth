struct VertexInput {
    @location(0) packed: vec4<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) tile_offset: vec3<f32>,
    @location(3) height_reach: f32,
    @location(4) tile_east: vec3<f32>,
    @location(5) tile_north: vec3<f32>,
    @location(6) tile_up: vec3<f32>,
    @location(7) color: vec4<f32>,
    @location(8) facade: vec4<u32>,
    @location(9) near_reach: f32,
}

struct VertexOutput {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) @interpolate(flat) up: vec3<f32>,
    @location(3) above_ground: f32,
    @location(4) @interpolate(flat) has_known_height: f32,
    @location(5) @interpolate(flat) color: vec4<f32>,
    @location(6) along: f32,
    @location(7) @interpolate(flat) facade: vec4<u32>,
    @location(8) @interpolate(flat) near_reach: f32,
}

const FLOOR_HEIGHT_M: f32 = 3.0;

fn linear_from_srgb(encoded: vec3<f32>) -> vec3<f32> {
    let low = encoded / 12.92;
    let high = pow((encoded + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, encoded <= vec3<f32>(0.04045));
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let lift = input.packed.z * input.height_reach * globals.exaggeration;
    let position = input.tile_offset
        + (input.tile_east * input.packed.x + input.tile_north * input.packed.y + up * lift);
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.view_position = position;
    output.normal = normalize(input.tile_east) * input.normal.x
        + normalize(input.tile_north) * input.normal.y
        + up * input.normal.z;
    output.up = up;
    output.above_ground = input.packed.w * input.height_reach;
    output.has_known_height = input.normal.w;
    output.color = vec4<f32>(linear_from_srgb(input.color.rgb), input.color.a);
    output.along = f32(input.facade.x) * 0.1;
    let turned = vec2<u32>(vec2<i32>(round(input.normal.xy * 127.0)) + 128);
    let wall_id = hashed(input.facade.y ^ hashed(turned.x * 257u + turned.y) ^ (input.facade.w << 16u));
    output.facade = vec4<u32>(input.facade.yzw, wall_id);
    output.near_reach = input.near_reach;
    return output;
}

@fragment
fn depth_main() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let normal = normalize(input.normal);
    let distance = length(input.view_position);
    let is_wall = 1.0 - clamp(dot(normal, input.up), 0.0, 1.0);
    let footprint = vec2<f32>(fwidth(input.along), fwidth(input.above_ground));
    let storey = input.above_ground / FLOOR_HEIGHT_M;
    let blur = max(footprint.y / FLOOR_HEIGHT_M, 0.0001);

    lit_at(input.view_position);
    let sky = sky_at(normal, input.up);

    var tint = mix(vec3<f32>(0.50, 0.42, 0.35), vec3<f32>(0.62, 0.59, 0.54), is_wall);
    if input.has_known_height < 0.5 {
        tint = vec3<f32>(0.27, 0.30, 0.34);
    }
    tint = mix(tint, input.color.rgb, input.color.a);

    let data = input.facade.z;
    let kind = data & 7u;
    let is_facade = facade_settings.shown > 0.5 && (is_wall > 0.5 || is_house_roof(data)) && kind > 0u;
    let has_relief = input.has_known_height > -0.5;
    if FADES_NEAR && is_facade && has_relief && is_wall > 0.99 && input.facade.x > 0u && faded_near(input.view_position, input.near_reach, input.clip.xy) {
        discard;
    }

    if !is_facade {
        if facade_settings.shown < 0.5 {
            let band = smoothstep(0.30, 0.30 + blur, fract(storey))
                * (1.0 - smoothstep(0.75 - blur, 0.75, fract(storey)));
            let visibility = is_wall * max(input.has_known_height, 0.0) * (1.0 - smoothstep(0.15, 0.45, blur));
            tint *= 1.0 - 0.35 * band * visibility;
        }
        let light = sky.ambient + sky.sunny * sun_visibility(input.view_position, normal);
        return vec4<f32>(finish(tint * light, input.view_position), 1.0);
    }

    let view = input.view_position / max(distance, 0.001);
    let along_axis = cross(input.up, normal);
    let ray = vec3<f32>(dot(view, along_axis), dot(view, input.up), max(-dot(view, normal), 0.03));
    let wall = wall_of(vec2<f32>(input.along, input.above_ground), footprint, f32(input.facade.x) * 0.1, f32(input.facade.y) * 0.1, data, input.facade.w, input.color, ray, sky.lights);
    let surface = painted_surface(wall);
    var lit = Lit(input.view_position, normal, input.up, along_axis, view, distance, footprint, 0.0, 0.0, input.view_position, richness(distance));
    if is_wall > 0.5 {
        lit.blocked = painted_shadow(wall, surface, lit);
    }
    return vec4<f32>(finish(lit_wall(surface, wall, lit), input.view_position), 1.0);
}
