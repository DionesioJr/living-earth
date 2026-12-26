
@fragment
fn fragment_shadow(input: VertexOutput) {
    let texel = textureSample(leaf_color, leaf_sampler, input.uv, i32(input.traits.y));
    if input.traits.x > 0.5 && texel.a < 0.5 {
        discard;
    }
}
