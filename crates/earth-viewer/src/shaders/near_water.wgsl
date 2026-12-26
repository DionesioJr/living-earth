struct NearTile {
    @location(1) tile: vec4<f32>,
}

@vertex
fn near_main(@location(0) ring: vec2<f32>, input: NearTile) -> VertexOutput {
    let radius = region.north.w;
    let from_eye = ring.x * radius;
    let metres = vec2<f32>(cos(ring.y), sin(ring.y)) * from_eye;
    let fraction = vec2<f32>(input.tile.x + metres.x * input.tile.z, input.tile.y - metres.y * input.tile.w);
    let texel = (fraction * f32(SAMPLES - 1u) + 0.5) / f32(SAMPLES);
    let node = vec2<u32>(clamp(fraction, vec2<f32>(0.0), vec2<f32>(1.0)) * f32(SAMPLES - 1u) + 0.5);
    let ground = textureLoad(surface_texture, node, 0).z * globals.exaggeration;
    let camera_up = globals.local_up.xyz;
    let fall = from_eye * from_eye / (2.0 * EARTH_RADIUS_M);
    let flat_position = region.east.xyz * metres.x + region.north.xyz * metres.y
        - camera_up * (region.east.w + fall);
    let up = normalize(camera_up + (region.east.xyz * metres.x + region.north.xyz * metres.y) / EARTH_RADIUS_M);
    let depth = smoothstep(0.0, 1.2, globals.sea_level - ground);
    let lift = wave_relief(flat_position, region_water(flat_position), radius).x * depth;
    let position = flat_position + up * lift;
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.texel = texel;
    output.up = up;
    output.view_position = position;
    output.near = 1.0;
    return output;
}
