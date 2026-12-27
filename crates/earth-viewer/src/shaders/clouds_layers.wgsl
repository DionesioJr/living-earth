const STRATUS_COVER: vec4<f32> = vec4<f32>(0.097, 0.251, 0.501, 0.767);
const STRATOCUMULUS_COVER: vec4<f32> = vec4<f32>(0.112, 0.261, 0.514, 0.78);
const CUMULUS_COVER: vec4<f32> = vec4<f32>(0.068, 0.165, 0.364, 0.646);
const ALTOCUMULUS_COVER: vec4<f32> = vec4<f32>(0.109, 0.257, 0.5, 0.757);
const ALTOSTRATUS_COVER: vec4<f32> = vec4<f32>(0.075, 0.223, 0.476, 0.73);
const CIRRUS_COVER: vec4<f32> = vec4<f32>(0.153, 0.314, 0.588, 0.856);
const CIRROCUMULUS_COVER: vec4<f32> = vec4<f32>(0.076, 0.227, 0.477, 0.721);
const CIRROSTRATUS_COVER: vec4<f32> = vec4<f32>(0.07, 0.222, 0.474, 0.722);
const LUMP_PERIOD: f32 = 2600.0;
const WISP_PERIOD: f32 = 130.0;
const WISPS_END: f32 = 14.0;
const LUMPS_END: f32 = 170.0;

fn calibrated(cover: f32, table: vec4<f32>) -> f32 {
    var data = array<f32, 6>(0.0, 0.1, 0.25, 0.5, 0.75, 1.0);
    var drawn = array<f32, 6>(0.0, table.x, table.y, table.z, table.w, 1.0);
    for (var knot = 1u; knot < 5u; knot += 1u) {
        if cover < data[knot] {
            return mix(drawn[knot - 1u], drawn[knot], (cover - data[knot - 1u]) / (data[knot] - data[knot - 1u]));
        }
    }
    return mix(drawn[4], drawn[5], saturate((cover - data[4]) * 4.0));
}

fn low_cover(cover: f32, form: f32) -> f32 {
    let step = saturate(form * 3.0);
    let first = mix(calibrated(cover, STRATUS_COVER), calibrated(cover, STRATOCUMULUS_COVER), step);
    return mix(first, calibrated(cover, CUMULUS_COVER), saturate(form * 3.0 - 1.0));
}

fn middle_cover(cover: f32, form: f32) -> f32 {
    return mix(calibrated(cover, ALTOCUMULUS_COVER), calibrated(cover, ALTOSTRATUS_COVER), form);
}

fn high_cover(cover: f32, form: f32) -> f32 {
    if form < 0.5 {
        return mix(calibrated(cover, CIRRUS_COVER), calibrated(cover, CIRROCUMULUS_COVER), saturate(form * 2.0));
    }
    return mix(calibrated(cover, CIRROCUMULUS_COVER), calibrated(cover, CIRROSTRATUS_COVER), saturate(form * 2.0 - 1.0));
}

fn phase_range() -> vec2<u32> {
    if single_phase < 0 {
        return vec2<u32>(0u, 2u);
    }
    return vec2<u32>(u32(single_phase), u32(single_phase) + 1u);
}

fn phase_mix(value: vec2<f32>, share: f32) -> f32 {
    if single_phase < 0 {
        return mix(value.x, value.y, share);
    }
    return value[single_phase];
}

fn phase_quantile(value: vec2<f32>, share: f32) -> f32 {
    if single_phase < 0 {
        return quantile_sum(value.x, value.y, share);
    }
    return value[single_phase];
}

fn low_extinction(relative: vec3<f32>, place: Place, sky: Sky, height: f32, footprint: f32, detail: u32) -> f32 {
    let data = sky.cover.x;
    let rise = (height - sky.base.x) / max(sky.thickness.x, 100.0);
    if data < 0.02 || rise <= 0.0 || rise >= 1.0 {
        return 0.0;
    }
    let form = sky.form.x;
    let cover = low_cover(data, form);
    let heaped = smoothstep(0.34, 0.66, form);
    let far = smoothstep(300.0, 2000.0, footprint);
    let lumpy = (1.0 - smoothstep(0.5 * LUMPS_END, LUMPS_END, footprint)) * select(1.0, 0.0, detail == PROBE);
    let lift = height - sky.base.x;
    let phases = phase_range();
    var value = vec2<f32>(0.0);
    var bumps = vec2<f32>(0.0);
    var points: array<vec3<f32>, 2>;
    for (var phase = phases.x; phase < phases.y; phase += 1u) {
        points[phase] = drifted(relative, place, sky.wind_low, LOW, phase);
        var shaped = points[phase];
        if lumpy > 0.0 {
            let boil = place.up * clouds.flow[LOW][phase] * 1.2;
            let lumps = volume_noise(shaped - boil, LUMP_PERIOD, footprint);
            bumps[phase] = (lumps.y - 0.5) * lumpy;
            shaped += (lumps.xzy - 0.5) * 420.0 * lumpy * heaped;
        }
        value[phase] = low_pattern(shaped, place.up, form, footprint, far);
    }
    let share = clouds.flow[LOW].z;
    var margin = phase_quantile(value, share) - (1.0 - cover);
    let room = min(cover, 1.0 - cover) * 2.0;
    let reachable = 0.75 * room + 0.12 + edge_width(footprint);
    if margin < -reachable {
        return 0.0;
    }
    if detail == PROBE {
        return 1.0;
    }
    var billow = vec2<f32>(0.0);
    if footprint < COARSE && detail != OUTLINE {
        for (var phase = phases.x; phase < phases.y; phase += 1u) {
            let boil = place.up * clouds.flow[LOW][phase] * 1.2;
            let noise = volume_noise(points[phase] - boil, 4800.0, footprint);
            billow[phase] = (noise.x - 0.5) * 1.3 + (noise.y - 0.5) * 0.7;
        }
    }
    let body = phase_mix(billow, share) * (1.0 - far);
    let lump = phase_mix(bumps, share);
    let bulge = (body * (0.2 + 0.45 * rise) + lump * 0.5 * rise) * mix(0.5, 1.0, heaped) * room;
    let attached = mix(1.0, smoothstep(-0.22, 0.02, margin), heaped);
    margin += min(bulge, 0.0) + max(bulge, 0.0) * attached;
    margin += smoothstep(0.7, 0.95, rise) * 0.15 * smoothstep(0.85, 1.0, form);
    let edge = edge_width(footprint);
    let across = smoothstep(-edge, edge, margin);
    if across <= 0.0 {
        return 0.0;
    }
    let core = saturate(margin / (0.45 * cover + 0.06));
    let dome = mix(0.2, 0.86, sqrt(core)) + body * 0.4 + lump * 0.85;
    let rolls = smoothstep(0.15, 0.34, form);
    let flat_top = mix(0.78 + 0.2 * core, 0.3 + 0.7 * core, rolls) + body * mix(0.15, 0.6, rolls) + lump * 0.4;
    let top = clamp(mix(flat_top, dome, heaped), 0.12, 1.0);
    cloud_top = top;
    let floor_softness = mix(0.3, 0.1, heaped);
    let ragged = max(body, 0.0) * 0.5 * (1.0 - heaped) + saturate(lump * 1.2 + body * 0.3) * 0.22 * heaped;
    let upward = smoothstep(ragged, ragged + floor_softness, rise) * (1.0 - smoothstep(top - 0.12, top, rise));
    let solid = across * upward * mix(0.25, 1.0, smoothstep(0.0, 0.4, core));
    var density = mix(solid, upward * cover * (1.0 - 0.3 * rise), far * smoothstep(8000.0, 20000.0, footprint));
    if detail == ERODED && density > 0.0 && footprint < 300.0 {
        let point = drifted(relative, place, sky.wind_low, LOW, u32(share > 0.5));
        let drifting = point - place.up * lift * 0.25;
        let coarse = textureSampleLevel(erosion_map, repeat_sampler, drifting / 1200.0, 0.0).x;
        let fine = textureSampleLevel(erosion_map, repeat_sampler, drifting.zxy / 300.0, 0.0).x;
        var grain = coarse * 0.75 + fine * 0.45 - 0.1;
        let close = 1.0 - smoothstep(4.0, WISPS_END, footprint);
        if close > 0.0 {
            let curl = vec3<f32>(fine, coarse, 1.0 - fine) * 0.35;
            let wisp = textureSampleLevel(erosion_map, repeat_sampler, drifting.yzx / WISP_PERIOD + curl, 0.0).y;
            grain += (wisp - 0.5) * 0.7 * close;
        }
        grain = saturate(grain);
        let bite = grain * mix(0.14, 0.44, saturate(rise * 1.6)) * (0.65 + 0.35 * heaped);
        density = saturate((density - bite) / (1.0 - bite));
    }
    return density * mix(0.018, 0.05, heaped) * (1.0 + sky.darkness);
}

fn middle_extinction(relative: vec3<f32>, place: Place, sky: Sky, height: f32, footprint: f32, detail: u32) -> f32 {
    let data = sky.cover.y;
    let rise = (height - sky.base.y) / max(sky.thickness.y, 100.0);
    if data < 0.02 || rise <= 0.0 || rise >= 1.0 {
        return 0.0;
    }
    let form = sky.form.y;
    let cover = middle_cover(data, form);
    let far = smoothstep(200.0, 1200.0, footprint);
    let phases = phase_range();
    var value = vec2<f32>(0.0);
    var billow = vec2<f32>(0.0);
    for (var phase = phases.x; phase < phases.y; phase += 1u) {
        let point = drifted(relative, place, sky.wind_middle, MIDDLE, phase);
        value[phase] = middle_pattern(point, place.up, form, footprint, far);
        if footprint < COARSE && detail != OUTLINE && detail != PROBE {
            billow[phase] = volume_noise(point, 2400.0, footprint).y - 0.5;
        }
    }
    let share = clouds.flow[MIDDLE].z;
    let body = phase_mix(billow, share) * (1.0 - far);
    var margin = phase_quantile(value, share) - (1.0 - cover);
    let edge = edge_width(footprint) + 0.05 * form;
    if detail == PROBE {
        return select(0.0, 1.0, margin > -edge - 0.15);
    }
    margin += body * 0.3 * min(cover, 1.0 - cover) * (1.0 - form);
    let across = smoothstep(-edge, edge, margin);
    if across <= 0.0 {
        return 0.0;
    }
    let core = saturate(margin / (0.4 * cover + 0.08));
    let top = mix(0.4 + 0.6 * sqrt(core) + body * 0.5, 1.0, form);
    cloud_top = top;
    let upward = smoothstep(0.0, 0.2, rise) * (1.0 - smoothstep(top - 0.3, top, rise));
    var density = across * upward * mix(0.35, 1.0, core);
    if detail == ERODED && density > 0.0 && footprint < 120.0 {
        let point = drifted(relative, place, sky.wind_middle, MIDDLE, u32(share > 0.5));
        let grain = textureSampleLevel(erosion_map, repeat_sampler, point / 500.0, 0.0).x;
        let bite = grain * 0.4 * (1.0 - 0.7 * form);
        density = saturate((density - bite) / (1.0 - bite));
    }
    return density * mix(0.03, 0.0035, form) * (1.0 + sky.darkness);
}

fn high_depth(relative: vec3<f32>, place: Place, sky: Sky, footprint: f32) -> f32 {
    let data = sky.cover.z;
    if data < 0.02 {
        return 0.0;
    }
    let form = sky.form.z;
    let cover = high_cover(data, form);
    var value = vec2<f32>(0.0);
    for (var phase = 0u; phase < 2u; phase += 1u) {
        let point = drifted(relative, place, sky.wind_high, HIGH, phase);
        value[phase] = high_pattern(point, place, sky, footprint);
    }
    let margin = quantile_sum(value.x, value.y, clouds.flow[HIGH].z) - (1.0 - cover);
    let edge = max(mix(0.16, 0.07, 1.0 - abs(form * 2.0 - 1.0)), edge_width(footprint));
    let core = saturate(margin / (0.5 * cover + 0.1));
    var strength = mix(0.08 + 0.75 * core * core, 0.45, saturate(form * 2.0));
    strength = mix(strength, 0.3 + 0.35 * core, saturate(form * 2.0 - 1.0));
    return smoothstep(-edge, edge, margin) * strength;
}

fn layer_extinction(layer: u32, relative: vec3<f32>, place: Place, sky: Sky, height: f32, footprint: f32, detail: u32) -> f32 {
    if layer == LOW {
        return low_extinction(relative, place, sky, height, footprint, detail);
    }
    return middle_extinction(relative, place, sky, height, footprint, detail);
}
