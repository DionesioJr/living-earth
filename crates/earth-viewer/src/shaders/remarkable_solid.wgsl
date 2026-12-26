const FRAME_M: f32 = 0.06;

fn grain(at: vec2<f32>) -> f32 {
    return fract(sin(dot(floor(at), vec2<f32>(12.9898, 78.233))) * 43758.547);
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let distance = length(input.view_position);
    let normal = facing_eye(input);
    let view = input.view_position / max(distance, 0.001);
    let lit = lighting(input, normal);
    var color = input.albedo * lit.color;
    let pixel = max(fwidth(input.surface.x) + fwidth(input.surface.y), 0.001);
    switch input.material {
        case ROOM: {
            let across = input.detail.x;
            let up_pane = input.detail.y;
            let width = input.detail.z;
            let seed = input.detail.w;
            let soft = max(fwidth(across), 0.002);
            let middle = abs(across - width * 0.5);
            let edge = min(min(across, width - across), middle);
            var frame = 1.0 - smoothstep(FRAME_M - soft, FRAME_M + soft, edge);
            frame = mix(frame, 0.08, smoothstep(0.1, 0.5, soft));
            let curtain = step(width * (0.62 + 0.3 * chance(seed, 4.0)), across) * step(chance(seed, 5.0), 0.6);
            let cosine = clamp(-dot(view, normal), 0.0, 1.0);
            let fresnel = 0.09 + 0.91 * pow(1.0 - cosine, 5.0);
            let inside = mix(input.albedo * 0.5, vec3<f32>(0.42, 0.38, 0.30), curtain) * lit.color * 0.55;
            var pane = mix(inside, mirrored_sky(reflect(view, normal), input.up), fresnel);
            let warm = glow(LAMP * room_light(seed) * lit.night);
            let lamp = 1.0 - 0.45 * smoothstep(0.0, 2.6, abs(across - width * 0.35)) - 0.25 * (1.0 - smoothstep(0.0, 1.6, up_pane));
            pane += warm * mix(0.85 * lamp, 0.42, curtain);
            color = mix(pane, vec3<f32>(0.20, 0.21, 0.21) * lit.color, frame);
        }
        case SOFFIT: {
            let reach = 1.0 - 0.6 * input.detail.x;
            color += glow(input.albedo * LAMP * room_light(input.detail.w) * lit.night * reach * 0.75);
        }
        case WATER: {
            let at = input.surface.xy;
            let ripple = vec2<f32>(sin(at.x * 2.3 + at.y * 1.1), sin(at.y * 2.9 - at.x * 0.7)) * 0.035;
            let side = normalize(cross(normal, vec3<f32>(0.0, 0.0, 1.0)));
            let tilted = normalize(normal + side * ripple.x + cross(normal, side) * ripple.y);
            let cosine = clamp(-dot(view, tilted), 0.0, 1.0);
            let fresnel = 0.03 + 0.97 * pow(1.0 - cosine, 5.0);
            color = mix(color, mirrored_sky(reflect(view, tilted), input.up), fresnel);
            color += glow(input.albedo * lit.night * 0.35);
        }
        case PLANTS: {
            let near = 1.0 - smoothstep(0.1, 0.6, pixel);
            color *= 1.0 + (grain(input.surface.xy / 0.22) - 0.5) * 0.7 * near
                + (grain(input.surface.xy / 1.4) - 0.5) * 0.35;
        }
        case PLANKS: {
            let near = 1.0 - smoothstep(0.04, 0.2, pixel);
            let board = fract((input.surface.x * 0.906 - input.surface.y * 0.423) / 0.3);
            color *= 1.0 - 0.3 * step(board, 0.08) * near;
        }
        case SIGN: {
            color += glow((input.albedo + vec3<f32>(0.10, 0.16, 0.30)) * lit.night * 0.9);
        }
        default: {}
    }
    return vec4<f32>(finish(color, input.view_position), 1.0);
}
