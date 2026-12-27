const PLAIN_ELEMENT: u32 = 0u;
const REVEAL_ELEMENT: u32 = 1u;
const PAINTED_ELEMENT: u32 = 2u;
const TRIM_ELEMENT: u32 = 4u;
const STONE_ELEMENT: u32 = 5u;
const WOOD_ELEMENT: u32 = 6u;
const METAL_ELEMENT: u32 = 7u;
const RAIL_GLASS_ELEMENT: u32 = 8u;
const PORCH_ELEMENT: u32 = 9u;
const BARS_ELEMENT: u32 = 10u;
const GLASS_ELEMENT: u32 = 11u;
const JOINERY_ELEMENT: u32 = 12u;

struct ReliefInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) plane: vec4<f32>,
    @location(3) at: vec2<f32>,
    @location(4) depth: f32,
    @location(5) hole: vec4<f32>,
    @location(6) facade: vec4<u32>,
    @location(7) color: vec4<f32>,
    @location(8) paint: vec4<f32>,
    @location(9) offset: vec3<f32>,
    @location(10) up: vec3<f32>,
    @location(11) reach: f32,
}

struct ReliefOutput {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) @interpolate(flat) normal: vec3<f32>,
    @location(2) @interpolate(flat) plane: vec3<f32>,
    @location(3) @interpolate(flat) up: vec3<f32>,
    @location(4) at: vec2<f32>,
    @location(5) depth: f32,
    @location(6) @interpolate(flat) hole: vec4<f32>,
    @location(7) @interpolate(flat) facade: vec4<u32>,
    @location(8) @interpolate(flat) color: vec4<f32>,
    @location(9) @interpolate(flat) paint: vec4<f32>,
    @location(10) @interpolate(flat) element: u32,
    @location(11) @interpolate(flat) reach: f32,
    @location(12) @interpolate(flat) thickness: f32,
}

fn decoded(encoded: vec3<f32>) -> vec3<f32> {
    let low = encoded / 12.92;
    let high = pow((encoded + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, encoded <= vec3<f32>(0.04045));
}

@vertex
fn vertex_main(input: ReliefInput) -> ReliefOutput {
    let position = input.position + input.offset;
    var output: ReliefOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.view_position = position;
    output.normal = input.normal.xyz;
    output.plane = input.plane.xyz;
    output.up = input.up;
    output.at = input.at;
    output.depth = input.depth;
    output.hole = input.hole;
    output.facade = input.facade;
    output.color = vec4<f32>(decoded(input.color.rgb), input.color.a);
    output.paint = input.paint;
    output.element = u32(round(input.normal.w * 127.0));
    output.reach = input.reach;
    output.thickness = input.plane.w * 127.0;
    return output;
}

fn element_paint(input: ReliefOutput, wall: Wall) -> vec3<f32> {
    if input.paint.a > 0.5 {
        return base_paint(wall) * input.paint.r;
    }
    return input.paint.rgb;
}

fn uses_painted_surface(element: u32) -> bool {
    return element == PLAIN_ELEMENT || element == PAINTED_ELEMENT || element == JOINERY_ELEMENT
        || element == GLASS_ELEMENT || element == REVEAL_ELEMENT || element == PORCH_ELEMENT;
}

@fragment
fn depth_main() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

@fragment
fn fragment_main(input: ReliefOutput) -> @location(0) vec4<f32> {
    let normal = normalize(input.normal);
    let plane = normalize(input.plane);
    let up = normalize(input.up);
    let along = cross(up, plane);
    let distance = length(input.view_position);
    let footprint = vec2<f32>(fwidth(input.at.x), fwidth(input.at.y));
    let surface_footprint = vec2<f32>(
        max(footprint.x, fwidth(input.depth) * 0.5),
        max(footprint.y, fwidth(input.depth) * 0.5),
    );
    let view = input.view_position / max(distance, 0.001);
    let element = input.element;
    if FADES_RELIEF && !faded_near(input.view_position + plane * input.depth, input.reach, input.clip.xy) {
        discard;
        return vec4<f32>(0.0);
    }
    let front = sky_at(plane, up);
    let ray = vec3<f32>(dot(view, along), dot(view, up), max(-dot(view, plane), 0.03));
    var wall = wall_of(input.at, max(surface_footprint, vec2<f32>(0.001)), f32(input.facade.x) * 0.1, f32(input.facade.y) * 0.1, input.facade.z, input.facade.w, input.color, ray, front.lights);

    let recessed = input.depth > 0.001 && input.hole.y > input.hole.x;
    var blocked = 0.0;
    var shut = 0.0;
    var shadow_at = input.view_position;
    if recessed {
        let sun = vec3<f32>(dot(front.towards, along), dot(front.towards, up), dot(front.towards, plane));
        let climb = input.depth / max(sun.z, 0.02);
        let exit = input.at + sun.xy * climb;
        let soft = vec2<f32>(0.012) + surface_footprint;
        let through = smoothstep(input.hole.xz - soft, input.hole.xz + soft, exit)
            * (1.0 - smoothstep(input.hole.yw - soft, input.hole.yw + soft, exit));
        blocked = 1.0 - through.x * through.y * step(0.02, sun.z);
        shadow_at += front.towards * min(climb, 12.0);
        let under_head = 1.0 - smoothstep(0.0, 0.5, input.hole.w - input.at.y);
        let by_jamb = 1.0 - smoothstep(0.0, 0.16, min(input.at.x - input.hole.x, input.hole.y - input.at.x));
        shut = clamp(input.depth * 0.45 + under_head * 0.25 + by_jamb * 0.15, 0.0, 0.55);
    }
    let lit = Lit(input.view_position, normal, up, along, view, distance, surface_footprint, blocked, shut, shadow_at, 1.0);
    let paint = element_paint(input, wall);

    var color = vec3<f32>(0.0);
    var coverage = 1.0;
    var surface: Surface;
    if uses_painted_surface(element) {
        surface = painted_surface(wall);
    }
    var shaded = wall;
    var is_solid = false;
    if element >= AIR_UNIT_ELEMENT {
        let detail = Detail(element, input.at, input.hole, paint, normal, up, view, input.view_position, surface_footprint);
        let found = detail_color(detail);
        return vec4<f32>(finish(found.rgb, input.view_position), found.a * thin_coverage(input.thickness, distance));
    }
    switch element {
        case PLAIN_ELEMENT, PAINTED_ELEMENT: {
            is_solid = true;
            if element == PAINTED_ELEMENT && input.depth > 0.001 {
                surface.reflectivity = max(surface.reflectivity, 0.36);
            }
        }
        case JOINERY_ELEMENT: {
            is_solid = true;
            surface.material = WOOD;
            surface.material_m = 0.9;
            shaded.kind = GLASS_OFFICE;
        }
        case GLASS_ELEMENT: {
            surface.reflectivity = max(surface.reflectivity, 0.38);
            let sky = sky_at(normal, up);
            let visible = sun_visibility(shadow_at, normal);
            let light = sky.ambient * (1.0 - shut) + sky.sunny * (1.0 - blocked) * visible;
            color = glazed(surface, lit, light, visible);
        }
        case RAIL_GLASS_ELEMENT: {
            let sky = sky_at(normal, up);
            let cosine = clamp(abs(dot(view, normal)), 0.0, 1.0);
            let fresnel = 0.10 + 0.90 * pow(1.0 - cosine, 5.0);
            let seen = reflected_scene(input.view_position, reflect(view, normal), up);
            let body = paint * (sky.ambient + sky.sunny * sun_visibility(input.view_position, plane));
            color = mix(body, seen, max(fresnel, 0.65));
            coverage = select(0.5, 0.75, fresnel > 0.45);
        }
        case BARS_ELEMENT: {
            let bars = repeated(input.at.x, 0.0, 0.022, 0.13, surface_footprint.x);
            let rails = repeated(input.at.y, 0.02, 0.035, 0.86, surface_footprint.y);
            let sky = sky_at(plane, up);
            color = paint * (sky.ambient + sky.sunny * sun_visibility(input.view_position, plane));
            coverage = clamp(max(bars, rails) * 1.25, 0.0, 1.0);
        }
        default: {
            is_solid = true;
            var material = PLASTER;
            var material_m = 2.5;
            if element == STONE_ELEMENT {
                material = CONCRETE;
                material_m = 1.8;
            } else if element == WOOD_ELEMENT {
                material = WOOD;
                material_m = 0.9;
            } else if element == METAL_ELEMENT {
                material = METAL_SHEET;
                material_m = 1.2;
            } else if element == REVEAL_ELEMENT || element == PORCH_ELEMENT {
                material = surface.material;
                material_m = surface.material_m;
            }
            surface = Surface(paint, material, material_m, 0.0, 0.2, vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0));
            shaded.kind = GLASS_OFFICE;
            shaded.seed = 0u;
            shaded.at = input.at + vec2<f32>(input.depth * abs(dot(normal, along)), input.depth * abs(dot(normal, up)));
        }
    }
    if is_solid {
        color = lit_wall(surface, shaded, lit);
    }
    return vec4<f32>(finish(color, input.view_position), coverage * thin_coverage(input.thickness, distance));
}
