const AIR_UNIT_ELEMENT: u32 = 13u;
const FOLIAGE_ELEMENT: u32 = 14u;
const CLOTH_ELEMENT: u32 = 15u;
const LAMP_ELEMENT: u32 = 16u;
const MEMBRANE_ELEMENT: u32 = 17u;
const SOLAR_ELEMENT: u32 = 18u;
const SMOOTH_ELEMENT: u32 = 19u;
const TILES_ELEMENT: u32 = 20u;

struct Detail {
    element: u32,
    at: vec2<f32>,
    frame: vec4<f32>,
    paint: vec3<f32>,
    normal: vec3<f32>,
    up: vec3<f32>,
    view: vec3<f32>,
    position: vec3<f32>,
    footprint: vec2<f32>,
}

fn thin_coverage(thickness_cm: f32, distance: f32) -> f32 {
    if thickness_cm < 0.5 {
        return 1.0;
    }
    let pixels = thickness_cm * 0.01 * globals.pixels_per_radian / max(distance, 0.1);
    return floor(smoothstep(0.45, 1.6, pixels) * 4.0 + 0.5) * 0.25;
}

fn air_unit_paint(detail: Detail) -> vec3<f32> {
    let size = vec2<f32>(detail.frame.y - detail.frame.x, detail.frame.w - detail.frame.z);
    let local = detail.at - detail.frame.xz;
    if size.x < 0.5 || size.y < 0.3 {
        return detail.paint;
    }
    let radius = size.y * 0.38;
    let from_fan = length(local - vec2<f32>(size.x * 0.36, size.y * 0.5));
    let soft = max(detail.footprint.x, 0.004);
    let disk = 1.0 - smoothstep(radius - soft, radius + soft, from_fan);
    let rings = repeated(from_fan, 0.0, 0.012, 0.035, soft);
    let vents = repeated(local.y, 0.04, 0.012, 0.05, detail.footprint.y) * covered(local.x, size.x * 0.74, size.x * 0.93, detail.footprint.x);
    let grille = mix(vec3<f32>(0.035, 0.038, 0.042), detail.paint * 0.75, rings);
    return mix(detail.paint * (1.0 - 0.45 * vents), grille, disk);
}

fn detail_color(detail: Detail) -> vec4<f32> {
    lit_at(detail.position);
    let sky = sky_at(detail.normal, detail.up);
    let visible = sun_visibility(detail.position, detail.normal);
    let light = sky.ambient + sky.sunny * visible;
    var paint = detail.paint;
    var coverage = 1.0;
    let span = max(vec2<f32>(detail.frame.y - detail.frame.x, detail.frame.w - detail.frame.z), vec2<f32>(0.01));
    let local = detail.at - detail.frame.xz;
    switch detail.element {
        case AIR_UNIT_ELEMENT: {
            paint = air_unit_paint(detail);
        }
        case FOLIAGE_ELEMENT: {
            let share = local / span - 0.5;
            let leaves = value_noise(detail.at * 17.0) * 0.65 + value_noise(detail.at * 41.0 + 9.0) * 0.35;
            let edge = 1.0 - smoothstep(0.28, 0.52, length(share * vec2<f32>(1.0, 0.9)));
            let far = smoothstep(0.02, 0.07, detail.footprint.x);
            coverage = mix(step(0.62, leaves + edge * 0.5), step(0.35, edge), far);
            paint *= mix(0.55 + 0.95 * value_noise(detail.at * 23.0 + 3.0), 1.0, far);
            let upward = sky_at(detail.up, detail.up);
            return vec4<f32>(paint * (upward.ambient * 1.2 + (upward.sunny + sky.sunny) * 0.5 * visible), coverage);
        }
        case CLOTH_ELEMENT: {
            paint *= 0.82 + 0.18 * value_noise(vec2<f32>(local.x * 11.0, local.y * 1.5));
        }
        case LAMP_ELEMENT: {
            return vec4<f32>(paint * light * 0.8 + glow(vec3<f32>(2.2, 1.35, 0.55)) * sky.lights, 1.0);
        }
        case MEMBRANE_ELEMENT: {
            let soft = 1.0 - smoothstep(0.05, 0.2, max(detail.footprint.x, detail.footprint.y));
            let seam = repeated(detail.at.y, 0.0, 0.025, 1.05, detail.footprint.y);
            let patches = value_noise(detail.at * 0.35) * 0.6 + value_noise(detail.at * 1.7) * 0.4;
            paint *= (0.82 + 0.34 * patches) * (1.0 - 0.3 * seam * soft);
        }
        case SOLAR_ELEMENT: {
            let grid = max(repeated(local.x, 0.0, 0.03, 1.05, detail.footprint.x), repeated(local.y, 0.0, 0.03, 0.66, detail.footprint.y));
            let cosine = clamp(abs(dot(detail.view, detail.normal)), 0.0, 1.0);
            let fresnel = 0.06 + 0.94 * pow(1.0 - cosine, 5.0);
            let seen = reflected_scene(detail.position, reflect(detail.view, detail.normal), detail.up);
            let body = mix(paint * light, vec3<f32>(0.5) * light, grid);
            return vec4<f32>(mix(body, seen, fresnel), 1.0);
        }
        case TILES_ELEMENT: {
            let groove = repeated(detail.at.x, 0.0, 0.09, 0.26, detail.footprint.x);
            let course = repeated(detail.at.y, 0.0, 0.02, 0.3, detail.footprint.y);
            paint *= 1.0 - 0.38 * groove + 0.12 - 0.22 * course;
        }
        default: {}
    }
    return vec4<f32>(paint * light, coverage);
}
