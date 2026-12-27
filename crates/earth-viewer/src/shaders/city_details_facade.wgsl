const REFLECT_GLASS: u32 = 29u;
const SHOP_GLASS: u32 = 30u;
const WALL_PANEL: u32 = 31u;
const ROAD_PAINT: u32 = 32u;
const GRIME: u32 = 33u;
const WEATHERED_METAL: u32 = 34u;

const ROOM_DEPTH_M: f32 = 3.6;
const ROOM_WIDTH_M: f32 = 4.4;
const ROOM_FLOOR_M: f32 = 0.3;
const ROOM_CEILING_M: f32 = 3.65;

fn wall_panels(uv: vec2<f32>) -> f32 {
    let pixel = pixel_size(uv);
    let size = vec2<f32>(1.4, 0.9);
    let cell = floor(uv / size);
    let inside = uv - cell * size;
    let edge = min(min(inside.x, size.x - inside.x), min(inside.y, size.y - inside.y));
    let tone = 1.0 + (speckle(cell) - 0.5) * 0.07;
    let run = smoothstep(0.55, 0.9, noise(vec2<f32>(uv.x / 0.16, uv.y / 2.4))) * 0.09;
    return tone * (1.0 - 0.35 * seam(edge, 0.007, pixel)) * (1.0 - run) * worn(uv);
}

fn road_paint(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let pixel = pixel_size(uv);
    let near = 1.0 - smoothstep(0.02, 0.1, pixel);
    let patchy = noise(uv / 0.55) * 0.65 + noise(uv / 0.13) * 0.35;
    let bare = smoothstep(0.52, 0.74, patchy);
    let grit = (speckle(floor(uv / 0.02)) - 0.5) * 0.3 * near;
    let road = vec3<f32>(0.19, 0.19, 0.185) * (1.0 + grit);
    let stone = pieces(uv, vec2<f32>(0.2, 0.1), 0.5);
    let joint = 1.0 - 0.3 * seam(stone.z, 0.004, pixel);
    return mix(albedo * (0.82 + grit), road, bare * 0.85) * joint;
}

fn weathered_metal(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let rust = smoothstep(0.6, 0.82, noise(uv / vec2<f32>(0.11, 0.35)) * 0.6 + noise(uv / 0.05) * 0.4);
    let salt = smoothstep(0.62, 0.9, noise(uv / 0.19 + vec2<f32>(4.0, 11.0))) * 0.25;
    let color = mix(albedo, vec3<f32>(0.22, 0.075, 0.02), rust * 0.75);
    return mix(color, vec3<f32>(0.6, 0.6, 0.57), salt);
}

fn grime_shows(uv: vec2<f32>) -> bool {
    let speck = speckle(floor(uv / 0.022));
    let cloud = noise(uv / 0.31) * 0.7 + noise(uv / 0.09) * 0.3;
    return speck < smoothstep(0.42, 0.8, cloud) * 0.7;
}

fn room_wall(at: vec2<f32>, seed: f32) -> vec3<f32> {
    let room = floor(seed);
    let paint = speckle(vec2<f32>(room, 5.0));
    var color = mix(vec3<f32>(0.52, 0.44, 0.31), vec3<f32>(0.30, 0.36, 0.38), step(0.5, paint));
    let shelf = floor(at.y / 0.55);
    let item = floor(at.x / 0.16);
    let inside = fract(at.y / 0.55);
    if at.y > 0.9 && at.y < 2.6 && fract(at.x / 2.2) > 0.12 {
        let hue = speckle(vec2<f32>(item, shelf + room));
        let tall = 0.35 + 0.5 * speckle(vec2<f32>(item + 7.0, shelf));
        if inside < tall && hue > 0.3 {
            color = vec3<f32>(hue * 0.55, 0.12 + 0.3 * fract(hue * 7.0), 0.1 + 0.3 * fract(hue * 13.0));
        }
        if inside > 0.9 {
            color = vec3<f32>(0.10, 0.07, 0.045);
        }
    }
    if at.y < 1.05 {
        color = vec3<f32>(0.14, 0.085, 0.05) * (1.0 + 0.25 * step(0.5, fract(at.x / 0.35)));
    }
    return color;
}

fn interior(along: f32, height: f32, ray: vec3<f32>) -> vec3<f32> {
    let into = max(ray.z, 0.05);
    var reach = ROOM_DEPTH_M / into;
    var surface = 0;
    if ray.y < -0.001 {
        let floor_reach = max(height - ROOM_FLOOR_M, 0.0) / -ray.y;
        if floor_reach < reach {
            reach = floor_reach;
            surface = 1;
        }
    }
    if ray.y > 0.001 {
        let ceiling_reach = max(ROOM_CEILING_M - height, 0.0) / ray.y;
        if ceiling_reach < reach {
            reach = ceiling_reach;
            surface = 2;
        }
    }
    let local = along - floor(along / ROOM_WIDTH_M) * ROOM_WIDTH_M;
    if abs(ray.x) > 0.001 {
        let side_reach = select(local, ROOM_WIDTH_M - local, ray.x > 0.0) / abs(ray.x);
        if side_reach < reach {
            reach = side_reach;
            surface = 3;
        }
    }
    let hit = vec3<f32>(along + ray.x * reach, height + ray.y * reach, into * reach);
    let seed = floor(along / ROOM_WIDTH_M);
    var color = room_wall(hit.xy, seed);
    if surface == 1 {
        let tile = floor(hit.xz / 0.45);
        color = vec3<f32>(0.20, 0.13, 0.08) * (0.85 + 0.3 * speckle(tile));
    }
    if surface == 2 {
        let lamp = step(abs(fract(hit.x / 1.5) - 0.5), 0.09) * step(abs(fract(hit.z / 1.6) - 0.5), 0.2);
        color = mix(vec3<f32>(0.25, 0.24, 0.22), vec3<f32>(1.6, 1.45, 1.1), lamp);
    }
    if surface == 3 {
        color = room_wall(vec2<f32>(hit.z, hit.y), seed + 3.0) * 0.75;
    }
    let near_reach = 1.5 / into;
    if near_reach < reach {
        let front = vec2<f32>(along + ray.x * near_reach, height + ray.y * near_reach);
        let spot = fract(front.x / 1.45);
        let top = abs(front.y - 1.05) < 0.03 && spot > 0.2 && spot < 0.72;
        let leg = front.y > ROOM_FLOOR_M && front.y < 1.05 && abs(spot - 0.46) < 0.025;
        let back = front.y > ROOM_FLOOR_M && front.y < 1.3 && abs(spot - 0.86) < 0.09 && fract(front.y / 0.28) > 0.35;
        if top || leg || back {
            color = vec3<f32>(0.045, 0.03, 0.022);
        }
    }
    return color * (1.0 - 0.35 * smoothstep(0.5, ROOM_DEPTH_M, hit.z));
}

fn mirrored(ray: vec3<f32>, normal: vec3<f32>, up: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let bounced = reflect(ray, normal);
    let lift = dot(bounced, up);
    let side = dot(bounced, cross(up, normal));
    let outline = 0.05 + 0.22 * noise(vec2<f32>(side * 9.0 + uv.x * 0.05, 3.0));
    let sky = sky_light(up, up) * PER_PI * (0.8 + 0.7 * clamp(lift, 0.0, 1.0));
    let city = sky_light(up, up) * PER_PI * vec3<f32>(0.30, 0.27, 0.23);
    var found = mix(city, sky, smoothstep(outline - 0.02, outline + 0.02, lift));
    if lift < -0.02 {
        found = sun_light(up, up) * PER_PI * vec3<f32>(0.20, 0.14, 0.11) + city * 0.4;
    }
    return found;
}

fn glazed(input: VertexOutput, normal: vec3<f32>, night: f32) -> vec3<f32> {
    let ray = normalize(input.view_position);
    let glance = 1.0 - abs(dot(normal, ray));
    let fresnel = 0.16 + 0.84 * pow(glance, 4.0);
    let day_fill = sky_light(input.up, input.up) * PER_PI;
    let warm = vec3<f32>(1.0, 0.82, 0.55);
    var inside: vec3<f32>;
    if input.material == SHOP_GLASS {
        let side = normalize(cross(input.up, input.normal));
        let local = vec3<f32>(dot(ray, side), dot(ray, input.up), -dot(ray, normal));
        let room = interior(input.uv.x, input.uv.y, local);
        inside = room * (day_fill * 0.55 + glow(warm * 0.55) * night);
    } else {
        let pane = floor(input.uv.x / 1.1);
        let drop = speckle(vec2<f32>(pane, floor(input.uv.y / 3.0)));
        let slat = 0.75 + 0.25 * step(0.3, fract(input.uv.y / 0.09));
        let blind = step(fract(input.uv.y / 3.0), drop * 0.7) * step(0.45, drop);
        let lit = step(0.7, speckle(vec2<f32>(floor(input.uv.x / 3.3), 9.0))) * night;
        inside = mix(input.albedo, vec3<f32>(0.45, 0.43, 0.38) * slat, blind) * day_fill * 0.7
            + glow(warm * 0.35) * lit;
    }
    let tint = mix(vec3<f32>(1.0), sqrt(input.albedo) * 2.2, 0.35);
    return mix(inside * tint, mirrored(ray, normal, input.up, input.uv), fresnel);
}
