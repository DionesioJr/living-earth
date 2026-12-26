struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) material: f32,
    @location(4) model_x: vec4<f32>,
    @location(5) model_y: vec4<f32>,
    @location(6) model_z: vec4<f32>,
    @location(7) model_origin: vec4<f32>,
    @location(8) flags: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) @interpolate(flat) material: u32,
    @location(4) @interpolate(flat) flags: vec4<f32>,
    @location(5) @interpolate(flat) up: vec3<f32>,
}

const PAINT: u32 = 0u;
const GLASS: u32 = 1u;
const METAL: u32 = 3u;
const HEADLIGHT: u32 = 4u;
const TAIL: u32 = 5u;
const REVERSING: u32 = 6u;
const CABIN: u32 = 7u;
const GLOW: u32 = 8u;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let model = mat4x4<f32>(input.model_x, input.model_y, input.model_z, input.model_origin);
    let position = (model * vec4<f32>(input.position, 1.0)).xyz;
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.view_position = position;
    output.normal = (model * vec4<f32>(input.normal, 0.0)).xyz;
    output.color = input.color;
    output.material = u32(round(input.material));
    output.flags = input.flags;
    output.up = normalize(globals.local_up);
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let distance = length(input.view_position);
    let view = -input.view_position / max(distance, 0.001);
    var normal = normalize(input.normal);
    if dot(normal, view) < 0.0 {
        normal = -normal;
    }
    let night = input.flags.x;
    var light = vec3<f32>(0.55 + 0.65 * max(dot(normal, globals.relief_light), 0.0));
    var sun = vec3<f32>(0.0);
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(input.up, globals.sun_direction);
        let day = smoothstep(-0.10, 0.10, elevation);
        let warmth = mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        let direct = max(dot(normal, globals.sun_direction), 0.0) * smoothstep(-0.02, 0.05, elevation);
        let level = 0.45 * (0.8 + 0.2 * dot(normal, input.up)) + 0.85 * direct;
        light = mix(vec3<f32>(0.065, 0.085, 0.16), level * warmth, day);
        sun = warmth * day;
    }
    let shade = cast_shadow(input.view_position, normal);
    light *= shade;
    let half_way = normalize(view + globals.sun_direction);
    let glint = max(dot(normal, half_way), 0.0);
    let grazing = pow(1.0 - max(dot(normal, view), 0.0), 4.0);
    var color = input.color * light;
    switch input.material {
        case PAINT: {
            color += sun * shade * pow(glint, 70.0) * 0.7 + globals.haze_color * grazing * 0.35;
        }
        case GLASS: {
            color += sun * shade * pow(glint, 200.0) * 1.2 + globals.haze_color * (0.10 + 0.5 * grazing);
        }
        case METAL: {
            color += sun * shade * pow(glint, 30.0) * 0.35;
        }
        case HEADLIGHT: {
            color = mix(color, vec3<f32>(2.8, 2.6, 2.1), night);
        }
        case TAIL: {
            let braking = input.flags.y;
            color = mix(color, vec3<f32>(0.55, 0.02, 0.01), night * (1.0 - braking));
            color = mix(color, vec3<f32>(2.4, 0.10, 0.05), braking);
        }
        case REVERSING: {
            color = mix(color, vec3<f32>(2.0, 2.0, 1.9), input.flags.z);
        }
        case CABIN: {
            let ambient = mix(1.0, 0.12, night);
            color = input.color * (0.5 * ambient + 0.45 * max(dot(normal, input.up), 0.0) * ambient)
                + input.color * sun * max(dot(normal, globals.sun_direction), 0.0) * shade * 0.3;
        }
        case GLOW: {
            color = input.color * mix(1.1, 0.9, night);
        }
        default: {}
    }
    return vec4<f32>(with_haze(color, distance), 1.0);
}
