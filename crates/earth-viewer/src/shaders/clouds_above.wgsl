fn layer_depth_toward(layer: u32, point: vec3<f32>, toward: vec3<f32>, start_height: f32, footprint: f32, steps: u32) -> f32 {
    let rise = max(dot(toward, clouds.up.xyz), 0.08);
    let bottom = select(clouds.bounds.z, clouds.bounds.x, layer == LOW);
    let top = select(clouds.bounds.w, clouds.bounds.y, layer == LOW);
    if top <= bottom {
        return 0.0;
    }
    let probe = point + toward * (0.5 * (bottom + top) - start_height) / rise;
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
        let at = point + toward * (height - start_height) / rise;
        depth += layer_extinction(layer, at, place, sky, height, footprint, SHAPED) * step / rise;
    }
    return depth;
}

fn high_depth_toward(point: vec3<f32>, toward: vec3<f32>, start_height: f32, footprint: f32) -> f32 {
    let rise = max(dot(toward, clouds.up.xyz), 0.08);
    let place = place_of(point + toward * 10000.0 / rise);
    let sky = sky_at(place);
    if sky.base.z <= start_height {
        return 0.0;
    }
    let at = point + toward * (sky.base.z - start_height) / rise;
    return high_depth(at, place_of(at), sky, footprint) / rise;
}

fn cloud_depth_above(point: vec3<f32>, toward: vec3<f32>, start_height: f32, footprint: f32) -> f32 {
    return layer_depth_toward(LOW, point, toward, start_height, footprint, 6u)
        + layer_depth_toward(MIDDLE, point, toward, start_height, footprint, 3u)
        + high_depth_toward(point, toward, start_height, footprint) * 0.5;
}
