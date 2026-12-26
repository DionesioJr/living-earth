struct Lanes {
    count: f32,
    width: f32,
    index: f32,
    across: f32,
    from_left: f32,
}

const TYRE_OFFSET_M: f32 = 0.82;
const SAND: vec3<f32> = vec3<f32>(0.29, 0.235, 0.155);
const WEED: vec3<f32> = vec3<f32>(0.055, 0.10, 0.018);
const MUD: vec3<f32> = vec3<f32>(0.13, 0.078, 0.040);
const IRON: vec3<f32> = vec3<f32>(0.072, 0.062, 0.055);
const SEAL: vec3<f32> = vec3<f32>(0.030, 0.030, 0.033);
const MANHOLE_EVERY_M: f32 = 37.0;
const DRAIN_EVERY_M: f32 = 27.0;
const PATCH_EVERY_M: f32 = 11.0;
const SEALED_EVERY_M: f32 = 19.0;

fn lanes_of(road: Road, painted_lanes: f32, insets: vec2<f32>) -> Lanes {
    let usable = max(2.0 * road.half_width - insets.x - insets.y, 1.0);
    var count = painted_lanes;
    if count < 1.0 {
        count = max(round(usable / 3.3), 1.0);
    }
    var lanes: Lanes;
    lanes.count = count;
    lanes.width = usable / count;
    lanes.from_left = road.half_width - road.at.x - insets.x;
    lanes.index = clamp(floor(lanes.from_left / lanes.width), 0.0, count - 1.0);
    lanes.across = lanes.from_left - (lanes.index + 0.5) * lanes.width;
    return lanes;
}

fn bell(value: f32, spread: f32) -> f32 {
    let scaled = value / spread;
    return exp(-scaled * scaled);
}

fn tyre_paths(lanes: Lanes) -> f32 {
    return bell(abs(lanes.across) - TYRE_OFFSET_M, 0.3);
}

fn thin(distance_m: f32, width: f32, pixel: f32) -> f32 {
    return covered(distance_m, -0.5 * width, 0.5 * width, pixel);
}

fn patched(road: Road, lanes: Lanes, found: Floor, wear: f32) -> Floor {
    var floor_now = found;
    let cell = floor(road.at.y / PATCH_EVERY_M);
    let key = cell * 16.0 + lanes.index;
    if chance(key, 21u, road.seed) >= 0.085 * wear {
        return floor_now;
    }
    let half = vec2<f32>(
        0.3 + 0.45 * lanes.width * chance(key, 22u, road.seed),
        0.7 + 2.3 * chance(key, 23u, road.seed),
    );
    let centre = vec2<f32>(
        (chance(key, 24u, road.seed) - 0.5) * max(lanes.width - 2.0 * half.x, 0.0),
        (cell + 0.5) * PATCH_EVERY_M + (chance(key, 25u, road.seed) - 0.5) * (PATCH_EVERY_M - 2.0 * half.y),
    );
    let ragged = 0.05 * (noise(road.at * 4.0, road.seed) - 0.5);
    let local = vec2<f32>(lanes.across - centre.x, road.at.y - centre.y) + ragged;
    let inside = covered(local.x, -half.x, half.x, road.pixel.x) * covered(local.y, -half.y, half.y, road.pixel.y);
    let edge = max(abs(local.x) - half.x, abs(local.y) - half.y);
    let fresh = chance(key, 26u, road.seed) < 0.55;
    let tone = select(vec3<f32>(0.155, 0.152, 0.147), vec3<f32>(0.072, 0.073, 0.078), fresh);
    let grain = dot(found.color, vec3<f32>(0.333)) / 0.11;
    floor_now.color = mix(floor_now.color, tone * clamp(grain, 0.7, 1.3), inside);
    floor_now.color = mix(floor_now.color, SEAL, 0.65 * thin(edge, 0.035, road.pixel.x));
    floor_now.normal = mix(floor_now.normal, vec3<f32>(0.0, 0.0, 1.0), 0.5 * inside);
    return floor_now;
}

fn corner(cell: vec2<f32>, seed: u32) -> vec2<f32> {
    let key = cell.x * 811.0 + cell.y;
    return cell + 0.15 + 0.7 * vec2<f32>(chance(key, 33u, seed), chance(key, 34u, seed));
}

fn plate_edge(at: vec2<f32>, seed: u32) -> f32 {
    let base = floor(at);
    var nearest = 9.0;
    var next = 9.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let reach = distance(at, corner(base + vec2<f32>(f32(x), f32(y)), seed));
            next = min(next, max(reach, nearest));
            nearest = min(nearest, reach);
        }
    }
    return 0.5 * (next - nearest);
}

fn cracked(road: Road, lanes: Lanes, found: Floor, wear: f32) -> Floor {
    var floor_now = found;
    if wear < 0.5 {
        return floor_now;
    }
    let area = noise(road.at / vec2<f32>(2.3, 7.0), road.seed + 31u);
    let gate = smoothstep(0.84 - 0.07 * wear, 0.94 - 0.06 * wear, area);
    let fatigue = tyre_paths(lanes) * step(0.7, noise(road.at / 3.7, road.seed + 39u)) * step(1.5, wear);
    if max(gate, fatigue) <= 0.0 {
        return floor_now;
    }
    let warp = vec2<f32>(noise(road.at * 3.1, road.seed + 35u), noise(road.at * 3.1, road.seed + 37u)) - 0.5;
    let wide = plate_edge((road.at + 0.35 * warp) / vec2<f32>(0.9, 1.5), road.seed) * 1.1;
    var cover = thin(wide, 0.008, road.pixel.x) * gate * step(0.45, noise(road.at * 0.9, road.seed + 41u));
    if fatigue > 0.0 {
        let small = plate_edge((road.at + 0.12 * warp) / 0.17, road.seed + 1u) * 0.17;
        cover = max(cover, thin(small, 0.006, road.pixel.x) * fatigue);
    }
    floor_now.color *= 1.0 - 0.45 * cover;
    return floor_now;
}

fn sealed(road: Road, lanes: Lanes, found: Floor, wear: f32) -> Floor {
    var floor_now = found;
    let wobble = 0.09 * (noise(vec2<f32>(road.at.y * 0.45, lanes.index), road.seed + 41u) - 0.5)
        + 0.015 * (noise(vec2<f32>(road.at.y * 5.0, lanes.index), road.seed + 42u) - 0.5);
    let along_gate = step(0.74 - 0.05 * wear, noise(vec2<f32>(road.at.y / 14.0, lanes.index * 3.0), road.seed + 43u));
    let boundary = to_nearest(lanes.from_left + wobble - 0.25, lanes.width);
    var cover = thin(boundary, 0.035, road.pixel.x) * along_gate;
    let cell = floor(road.at.y / SEALED_EVERY_M);
    if chance(cell, 45u, road.seed) < 0.13 * wear {
        let place = (cell + 0.2 + 0.6 * chance(cell, 46u, road.seed)) * SEALED_EVERY_M;
        let bend = 0.18 * (noise(vec2<f32>(road.at.x * 1.3, cell), road.seed + 47u) - 0.5);
        cover = max(cover, thin(road.at.y - place + bend, 0.035, road.pixel.y));
    }
    floor_now.color = mix(floor_now.color, SEAL, 0.55 * cover);
    floor_now.gloss = mix(floor_now.gloss, 0.45, cover);
    return floor_now;
}

fn oiled(road: Road, lanes: Lanes, found: Floor, wear: f32, clearance: f32) -> Floor {
    var floor_now = found;
    let blot = 0.65 * noise(vec2<f32>(lanes.across * 3.0, road.at.y * 0.7), road.seed + 51u)
        + 0.35 * noise(road.at * 7.0, road.seed + 53u);
    let waiting = 1.0 + 0.8 * (1.0 - smoothstep(4.0, 22.0, clearance));
    let stain = smoothstep(0.56, 0.82, blot) * bell(lanes.across, 0.34) * min((0.16 + 0.07 * wear) * waiting, 0.55);
    floor_now.color *= 1.0 - stain;
    floor_now.gloss += 0.35 * stain;
    return floor_now;
}

fn manholes(road: Road, lanes: Lanes, found: Floor) -> Floor {
    var floor_now = found;
    let cell = floor(road.at.y / MANHOLE_EVERY_M);
    if chance(cell, 61u, road.seed) > 0.65 {
        return floor_now;
    }
    let lane = floor(chance(cell, 62u, road.seed) * lanes.count);
    let centre = vec2<f32>(
        (lane + 0.5) * lanes.width + (chance(cell, 63u, road.seed) - 0.5) * 0.9,
        (cell + 0.15 + 0.7 * chance(cell, 64u, road.seed)) * MANHOLE_EVERY_M,
    );
    let local = vec2<f32>(lanes.from_left - centre.x, road.at.y - centre.y);
    let radius = length(local);
    if radius > 0.6 {
        return floor_now;
    }
    let pixel = max(road.pixel.x, road.pixel.y);
    let collar = covered(radius, 0.0, 0.46, pixel);
    let lid = covered(radius, 0.0, 0.33, pixel);
    floor_now.color = mix(floor_now.color, floor_now.color * 0.72, collar);
    let studs = step(0.0, sin(local.x * 90.0) * sin(local.y * 90.0));
    let iron = IRON * mix(1.0, 0.75 + 0.5 * studs, clamp(0.03 / pixel, 0.0, 1.0));
    floor_now.color = mix(floor_now.color, iron, lid);
    floor_now.color = mix(floor_now.color, SEAL, thin(radius - 0.29, 0.025, pixel));
    floor_now.gloss = mix(floor_now.gloss, 0.5, lid);
    floor_now.normal = mix(floor_now.normal, vec3<f32>(0.0, 0.0, 1.0), lid);
    return floor_now;
}

fn drains(road: Road, found: Floor) -> Floor {
    var floor_now = found;
    let cell = floor(road.at.y / DRAIN_EVERY_M);
    let side = select(-1.0, 1.0, chance(cell, 71u, road.seed) < 0.5);
    let centre = (cell + 0.2 + 0.6 * chance(cell, 72u, road.seed)) * DRAIN_EVERY_M;
    let local = vec2<f32>(road.at.x - side * (road.half_width - 0.24), road.at.y - centre);
    if abs(local.x) > 0.5 || abs(local.y) > 0.8 {
        return floor_now;
    }
    let frame = covered(local.x, -0.2, 0.2, road.pixel.x) * covered(local.y, -0.48, 0.48, road.pixel.y);
    let grate = covered(local.x, -0.16, 0.16, road.pixel.x) * covered(local.y, -0.43, 0.43, road.pixel.y);
    floor_now.color = mix(floor_now.color, IRON * 1.3, frame);
    let slot = thin(to_nearest(local.y, 0.085), 0.045, road.pixel.y);
    floor_now.color = mix(floor_now.color, vec3<f32>(0.008), grate * slot);
    floor_now.gloss = mix(floor_now.gloss, 0.35, frame);
    return floor_now;
}

fn edged(road: Road, found: Floor, wear: f32, strength: f32) -> Floor {
    var floor_now = found;
    let edge = road.half_width - abs(road.at.x);
    let drift = noise(road.at * vec2<f32>(2.0, 0.6), road.seed + 81u);
    let grain = noise(road.at * 23.0, road.seed + 83u);
    let heaps = smoothstep(0.25, 0.75, noise(road.at / vec2<f32>(1.0, 6.5), road.seed + 87u));
    let sand = smoothstep(0.12 + 0.55 * drift, 0.0, edge - 0.12 * grain) * (0.35 + 0.18 * wear) * (0.3 + 0.7 * heaps) * strength;
    floor_now.color = mix(floor_now.color, SAND * (0.8 + 0.4 * grain), sand);
    floor_now.gloss *= 1.0 - sand;
    let tuft = smoothstep(0.62, 0.78, noise(road.at * vec2<f32>(5.0, 2.2), road.seed + 85u));
    let weeds = tuft * step(0.42, grain) * smoothstep(0.05 + 0.09 * wear, 0.0, edge) * step(1.5, wear);
    floor_now.color = mix(floor_now.color, WEED * (0.7 + 0.8 * grain), weeds);
    return floor_now;
}

fn paved_wear(road: Road, lanes: Lanes, found: Floor, material: i32, wear: f32, clearance: f32, highway: bool) -> Floor {
    var floor_now = found;
    let tyres = tyre_paths(lanes) * (0.6 + 0.4 * noise(road.at / vec2<f32>(0.9, 9.0), road.seed + 91u));
    floor_now.color *= 1.0 + 0.11 * tyres;
    floor_now.gloss += tyres * select(0.14, 0.24, material == SETT);
    let smooth_floor = material == ASPHALT || material == CONCRETE;
    if smooth_floor {
        if material == ASPHALT {
            floor_now = patched(road, lanes, floor_now, wear);
            floor_now = sealed(road, lanes, floor_now, wear);
        }
        floor_now = cracked(road, lanes, floor_now, wear);
    }
    floor_now = oiled(road, lanes, floor_now, wear, clearance);
    if !highway {
        floor_now = manholes(road, lanes, floor_now);
        floor_now = drains(road, floor_now);
    }
    return edged(road, floor_now, wear, select(1.0, 0.3, highway));
}

fn loose_wear(road: Road, found: Floor, material: i32, wear: f32) -> Floor {
    var floor_now = found;
    let wander = 0.5 * (noise(vec2<f32>(road.at.y / 9.0, 0.5), road.seed + 93u) - 0.5);
    let lane = max(road.half_width * 2.0 / max(round(road.half_width / 2.6), 1.0), 1.0);
    let across = to_nearest(road.at.x + wander + 0.5 * lane * step(3.9, road.half_width), lane);
    let rut = bell(abs(across) - min(0.75, road.half_width * 0.55), 0.28);
    let loose = noise(road.at * 9.0, road.seed + 95u);
    if material == GRAVEL {
        floor_now.color *= 1.0 + 0.18 * rut - 0.08 * loose;
    } else {
        floor_now.color *= mix(1.0, 0.68, rut) * (0.9 + 0.2 * loose);
        floor_now.normal = mix(floor_now.normal, vec3<f32>(0.0, 0.0, 1.0), 0.7 * rut);
        let pool = 0.55 * noise(road.at * vec2<f32>(0.55, 0.3), road.seed + 97u)
            + 0.3 * noise(road.at * 1.7, road.seed + 99u)
            + 0.15 * noise(road.at * 6.0, road.seed + 98u);
        let low = 0.35 + 0.65 * rut;
        let mud = smoothstep(0.62, 0.70, pool) * low;
        let dried = smoothstep(0.55, 0.62, pool) * low * (1.0 - mud);
        floor_now.color = mix(floor_now.color, floor_now.color * 1.18, dried);
        floor_now.color = mix(floor_now.color, mix(floor_now.color, MUD, 0.7), mud);
        floor_now.normal = mix(floor_now.normal, vec3<f32>(0.0, 0.0, 1.0), mud);
        floor_now.gloss = 0.45 * mud;
    }
    let edge = road.half_width - abs(road.at.x);
    let green = smoothstep(0.52, 0.72, noise(road.at * vec2<f32>(2.4, 1.3), road.seed + 101u));
    let ridge = bell(across, 0.3) * 0.7 + smoothstep(0.8, 0.1, edge);
    let weeds = green * min(ridge, 1.0) * step(0.45, noise(road.at * 17.0, road.seed + 103u))
        * (0.35 + 0.2 * wear);
    floor_now.color = mix(floor_now.color, WEED * (0.6 + loose), weeds);
    return floor_now;
}
