@group(1) @binding(11) var shade_output: texture_storage_2d<rgba8unorm, write>;

fn layer_depth(layer: u32, ground: vec3<f32>, start_height: f32, footprint: f32, steps: u32) -> f32 {
    let sun = clouds.sun.xyz;
    let rise = max(dot(sun, clouds.up.xyz), 0.08);
    let bottom = select(clouds.bounds.z, clouds.bounds.x, layer == LOW);
    let top = select(clouds.bounds.w, clouds.bounds.y, layer == LOW);
    if top <= bottom {
        return 0.0;
    }
    let probe = ground + sun * (0.5 * (bottom + top) - start_height) / rise;
    let place = place_of(probe);
    let sky = sky_at(place);
    let index = select(1u, 0u, layer == LOW);
    let from_height = max(sky.base[index], start_height);
    let span = sky.base[index] + sky.thickness[index] - from_height;
    if sky.cover[index] < 0.02 || span <= 0.0 {
        return 0.0;
    }
    var depth = 0.0;
    let step = span / f32(steps);
    for (var sample = 0u; sample < steps; sample += 1u) {
        let height = from_height + (f32(sample) + 0.5) * step;
        let point = ground + sun * (height - start_height) / rise;
        depth += layer_extinction(layer, point, place, sky, height, footprint, SHAPED) * step / rise;
    }
    return depth;
}

@compute @workgroup_size(8, 8)
fn shade_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<f32>(textureDimensions(shade_output));
    let warped = (vec2<f32>(id.xy) + 0.5) / size * 2.0 - 1.0;
    let level = warped * abs(warped) * clouds.east.w;
    let footprint = max(4.0 * max(abs(warped.x), abs(warped.y)) * clouds.east.w / size.x, 30.0);
    let drop = clouds.north.w - clouds.world.y + dot(level, level) / (2.0 * EARTH_RADIUS);
    let ground = clouds.east.xyz * level.x + clouds.north.xyz * level.y - clouds.up.xyz * drop;
    let start_height = clouds.world.y;
    var depth = layer_depth(LOW, ground, start_height, footprint, 8u) + layer_depth(MIDDLE, ground, start_height, footprint, 4u);
    let rise = max(dot(clouds.sun.xyz, clouds.up.xyz), 0.08);
    let place = place_of(ground + clouds.sun.xyz * 10000.0 / rise);
    let sky = sky_at(place);
    let above = ground + clouds.sun.xyz * (sky.base.z - start_height) / rise;
    depth += high_depth(above, place_of(above), sky, footprint) * 0.5 / rise;
    let hidden = 1.0 - exp(-depth * 0.6);
    textureStore(shade_output, id.xy, vec4<f32>(hidden, 0.0, 0.0, 1.0));
}
