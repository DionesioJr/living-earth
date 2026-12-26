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
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) @interpolate(flat) up: vec3<f32>,
    @location(3) above_ground: f32,
    @location(4) @interpolate(flat) has_known_height: f32,
    @location(5) @interpolate(flat) color: vec4<f32>,
    @location(6) along: f32,
    @location(7) @interpolate(flat) facade: vec4<u32>,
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
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let normal = normalize(input.normal);
    let distance = length(input.view_position);
    let is_wall = 1.0 - clamp(dot(normal, input.up), 0.0, 1.0);
    let footprint = vec2<f32>(fwidth(input.along), fwidth(input.above_ground));
    let storey = input.above_ground / FLOOR_HEIGHT_M;
    let blur = max(footprint.y / FLOOR_HEIGHT_M, 0.0001);

    var light = vec3<f32>(0.55 + 0.65 * max(dot(normal, globals.relief_light), 0.0));
    var day = 1.0;
    var lights = 0.0;
    var direct = 0.0;
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(input.up, globals.sun_direction);
        day = smoothstep(-0.10, 0.10, elevation);
        lights = 1.0 - smoothstep(-0.04, 0.12, elevation);
        let warmth = mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        direct = max(dot(normal, globals.sun_direction), 0.0) * smoothstep(-0.02, 0.05, elevation);
        let sky_view = 0.75 + 0.25 * dot(normal, input.up);
        let sunlit = warmth * (0.45 * sky_view + 0.85 * direct);
        light = mix(vec3<f32>(0.065, 0.085, 0.16) * sky_view, sunlit, day);
    }

    var tint = mix(vec3<f32>(0.50, 0.42, 0.35), vec3<f32>(0.62, 0.59, 0.54), is_wall);
    if input.has_known_height < 0.5 {
        tint = vec3<f32>(0.27, 0.30, 0.34);
    }
    tint = mix(tint, input.color.rgb, input.color.a);

    let data = input.facade.z;
    let kind = data & 7u;
    let is_facade = facade_settings.shown > 0.5 && (is_wall > 0.5 || is_house_roof(data)) && kind > 0u;
    var wall: Wall;
    wall.at = vec2<f32>(input.along, input.above_ground);
    wall.footprint = footprint;
    wall.kind = kind;
    wall.data = data;
    wall.length_m = f32(input.facade.x) * 0.1;
    wall.height_m = f32(input.facade.y) * 0.1;
    wall.floor_m = wall.height_m / f32(max((data >> 3u) & 127u, 1u));
    wall.style = (data >> 3u) & 63u;
    wall.seed = hashed(select(data >> 10u, data >> 9u, kind == DESCRIBED) + kind * 128u);
    wall.id = input.facade.w;
    wall.has_real_color = input.color.a;
    wall.lights = lights;
    wall.base = mix(palette(kind, chance(wall.seed, 9u)), input.color.rgb, input.color.a);
    let view = input.view_position / max(distance, 0.001);
    let along_axis = cross(input.up, normal);
    wall.ray = vec3<f32>(dot(view, along_axis), dot(view, input.up), max(-dot(view, normal), 0.03));

    var surface: Surface;
    surface.material = PLASTER;
    surface.material_m = 2.5;
    if is_facade {
        surface = facade(wall);
    }
    light *= cast_shadow(input.view_position, normal);
    let scale = 1.0 / surface.material_m;
    let relief = textureSampleGrad(
        facade_materials,
        facade_sampler,
        wall.at * vec2<f32>(scale, -scale),
        surface.material,
        vec2<f32>(footprint.x * scale, 0.0),
        vec2<f32>(0.0, footprint.y * scale),
    ).r;

    if !is_facade {
        if facade_settings.shown < 0.5 {
            let band = smoothstep(0.30, 0.30 + blur, fract(storey))
                * (1.0 - smoothstep(0.75 - blur, 0.75, fract(storey)));
            let visibility = is_wall * input.has_known_height * (1.0 - smoothstep(0.15, 0.45, blur));
            tint *= 1.0 - 0.35 * band * visibility;
        }
        return vec4<f32>(with_haze(tint * light, distance), 1.0);
    }

    var albedo = surface.albedo;
    if surface.material == PAINTED_TILES {
        albedo = mix(vec3<f32>(0.04, 0.10, 0.32), vec3<f32>(0.70, 0.72, 0.70), relief);
    } else {
        albedo *= 1.0 + (relief - 0.5) * 0.7;
    }
    albedo *= mix(0.78, 1.0, smoothstep(0.0, 2.5, input.above_ground));
    var color = albedo * light;
    if surface.glass > 0.0 {
        let cosine = clamp(-dot(view, normal), 0.0, 1.0);
        let fresnel = surface.reflectivity + (1.0 - surface.reflectivity) * pow(1.0 - cosine, 5.0);
        let mirrored = reflect(view, normal);
        let sky = reflected_sky(mirrored, input.up, day) * surface.glass_tint;
        let glint = pow(max(dot(mirrored, globals.sun_direction), 0.0), 300.0) * step(0.001, direct) * globals.uses_real_sun;
        let inside = surface.inside * light * 0.35 + surface.glow;
        let pane = mix(inside, sky, fresnel) + vec3<f32>(3.0, 2.7, 2.2) * glint * fresnel;
        color = mix(color, pane, surface.glass);
    }
    return vec4<f32>(with_haze(color, distance), 1.0);
}
