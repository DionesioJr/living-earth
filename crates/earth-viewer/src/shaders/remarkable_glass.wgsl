@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let distance = length(input.view_position);
    let normal = facing_eye(input);
    let view = input.view_position / max(distance, 0.001);
    let lit = lighting(input, normal);
    let cosine = clamp(-dot(view, normal), 0.0, 1.0);
    let fresnel = 0.06 + 0.94 * pow(1.0 - cosine, 5.0);
    let alpha = clamp(0.3 + 0.65 * fresnel, 0.0, 0.92);
    let body = input.albedo * lit.color * 0.22 + glow(input.albedo * LAMP * lit.night * 0.12);
    let sky = mirrored_sky(reflect(view, normal), input.up) * fresnel;
    let color = finish((body + sky) / alpha, input.view_position);
    return vec4<f32>(color * alpha, alpha);
}
