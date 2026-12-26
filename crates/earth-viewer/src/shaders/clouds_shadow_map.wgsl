@group(1) @binding(11) var shade_output: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(8, 8)
fn shade_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<f32>(textureDimensions(shade_output));
    let texel = id.xy + vec2<u32>(0u, u32(clouds.frame.w));
    let warped = (vec2<f32>(texel) + 0.5) / size * 2.0 - 1.0;
    let level = warped * abs(warped) * clouds.east.w;
    let footprint = max(4.0 * max(abs(warped.x), abs(warped.y)) * clouds.east.w / size.x, 30.0);
    let drop = clouds.north.w - clouds.world.y + dot(level, level) / (2.0 * EARTH_RADIUS);
    let ground = clouds.east.xyz * level.x + clouds.north.xyz * level.y - clouds.up.xyz * drop;
    let depth = cloud_depth_above(ground, clouds.sun.xyz, clouds.world.y, footprint);
    let hidden = 1.0 - exp(-depth * 0.6);
    textureStore(shade_output, texel, vec4<f32>(hidden, 0.0, 0.0, 1.0));
}
