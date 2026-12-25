@fragment
fn fragment_shadow(input: VertexOutput) {
    let texel = textureSample(leaves, leaves_sampler, input.uv);
    let material = input.traits.x;
    if material != WOOD && material != MASS && texel.a < 0.5 {
        discard;
    }
}
