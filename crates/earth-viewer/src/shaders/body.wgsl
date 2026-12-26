struct VertexInput {
    @builtin(vertex_index) index: u32,
    @location(0) center: vec3<f32>,
    @location(1) radius: f32,
    @location(2) color: vec3<f32>,
    @location(3) half_extent: f32,
    @location(4) light_direction: vec3<f32>,
    @location(5) kind: u32,
    @location(6) axis: vec3<f32>,
    @location(7) inner_fraction: f32,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) position: vec3<f32>,
    @location(1) corner: vec2<f32>,
    @location(2) @interpolate(flat) center: vec3<f32>,
    @location(3) @interpolate(flat) color: vec3<f32>,
    @location(4) @interpolate(flat) light_direction: vec3<f32>,
    @location(5) @interpolate(flat) kind: u32,
    @location(6) @interpolate(flat) inner_fraction: f32,
    @location(7) @interpolate(flat) axis: vec3<f32>,
}

const KIND_LIT: u32 = 0u;
const KIND_EMISSIVE: u32 = 1u;
const KIND_MARKER: u32 = 2u;
const KIND_GLOW: u32 = 3u;
const KIND_RING: u32 = 4u;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let corner = vec2<f32>(
        f32(input.index & 1u) * 2.0 - 1.0,
        f32(input.index >> 1u) * 2.0 - 1.0,
    );
    var facing = -normalize(input.center);
    var reference = globals.camera_up.xyz;
    if input.kind == KIND_RING {
        facing = input.axis;
        reference = select(
            vec3<f32>(1.0, 0.0, 0.0),
            vec3<f32>(0.0, 0.0, 1.0),
            abs(input.axis.z) < 0.7,
        );
    }
    let right = normalize(cross(reference, facing));
    let up = cross(facing, right);
    let offset = (right * corner.x + up * corner.y) * input.half_extent;
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(input.center + offset, 1.0);
    output.position = (input.center + offset) / input.radius;
    output.corner = corner;
    output.center = input.center / input.radius;
    output.color = input.color;
    output.light_direction = input.light_direction;
    output.kind = input.kind;
    output.inner_fraction = input.inner_fraction;
    output.axis = input.axis;
    return output;
}

fn ring_density(radius: f32, blur: f32) -> f32 {
    let edge = max(blur, 0.0005);
    let inner_ring = smoothstep(0.546, 0.546 + edge, radius) * 0.22;
    let bright_ring = smoothstep(0.672, 0.680, radius) * 0.68;
    let gap = smoothstep(0.859, 0.859 + edge, radius) - smoothstep(0.893, 0.893 + edge, radius);
    let outer_ring = 1.0 - 0.3 * smoothstep(0.893, 0.893 + edge, radius);
    let outer_edge = 1.0 - smoothstep(1.0 - edge, 1.0, radius);
    return (inner_ring + bright_ring) * (1.0 - 0.92 * gap) * outer_ring * outer_edge;
}

fn air_in_front(ray: vec3<f32>) -> vec3<f32> {
    if globals.physical_sky > 0.5 {
        if globals.view_radius >= AIR_TOP_KM {
            return vec3<f32>(0.0);
        }
        return tone(sky_radiance(ray));
    }
    let elevation = clamp(dot(ray, globals.local_up), 0.0, 1.0);
    let zenith = sky_light(globals.local_up, globals.local_up) * PER_PI * 0.8;
    return tone(mix(zenith, globals.haze_color, pow(1.0 - elevation, 5.0))) * globals.sky;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let direction = normalize(input.position);
    let along = dot(direction, input.center);
    let miss = input.center - direction * along;
    let inside = 1.0 - dot(miss, miss);
    let disc_edge = max(fwidth(inside), 0.000001);
    let radius = length(input.corner);
    let radius_edge = max(fwidth(radius), 0.000001);

    if input.kind == KIND_GLOW {
        let start = input.inner_fraction;
        let falloff = clamp((1.0 - radius) / (1.0 - start), 0.0, 1.0);
        return vec4<f32>(input.color * pow(falloff, 3.0) * 0.28, 0.0);
    }
    if input.kind == KIND_MARKER {
        let ring = 1.0 - smoothstep(0.0, 1.6 * radius_edge, abs(radius - 0.8));
        let dot_edge = 1.0 - smoothstep(0.2, 0.2 + radius_edge, radius);
        let alpha = max(ring * 0.8, dot_edge);
        if alpha < 0.01 {
            discard;
        }
        return vec4<f32>(mix(input.color, vec3<f32>(1.0), 0.25) * alpha, alpha);
    }
    if input.kind == KIND_RING {
        let alpha = ring_density(radius, radius_edge);
        let light = dot(input.axis, input.light_direction);
        let view = dot(input.axis, -direction);
        let same_side = select(0.35, 1.0, light * view > 0.0);
        let point = input.position - input.center;
        let toward_sun = dot(point, input.light_direction);
        let shadow_miss = length(point - input.light_direction * toward_sun);
        let shadowed = toward_sun < 0.0 && shadow_miss < input.inner_fraction;
        let lit = select(0.25 + 0.75 * same_side, 0.12, shadowed);
        return vec4<f32>(input.color * lit * alpha, alpha);
    }

    let alpha = clamp(inside / disc_edge + 0.5, 0.0, 1.0);
    if alpha <= 0.0 {
        discard;
    }
    if input.kind == KIND_EMISSIVE {
        let limb = sqrt(max(inside, 0.0));
        let color = input.color * (0.75 + 0.45 * limb);
        return vec4<f32>(color, alpha);
    }
    let surface = direction * (along - sqrt(max(inside, 0.0)));
    let normal = normalize(surface - input.center);
    let fill = max(dot(normal, -direction), 0.0);
    let sun = max(dot(normal, input.light_direction), 0.0);
    let night_boost = 1.0 + globals.sky * (1.0 - globals.daylight);
    let lit = input.color * (input.inner_fraction * fill + 1.1 * sun) * night_boost;
    return vec4<f32>(lit + air_in_front(direction), alpha);
}
