struct Reflection {
    near: f32,
    width: f32,
    height: f32,
    fade: f32,
}

@group(3) @binding(0) var scene_color: texture_2d<f32>;
@group(3) @binding(1) var scene_depth: texture_depth_multisampled_2d;
@group(3) @binding(2) var<uniform> reflection: Reflection;

const MARCH_STEPS: i32 = 56;
const REFINE_STEPS: i32 = 6;
const BLUR_TAPS: i32 = 9;
const NOTHING_M: f32 = 1.0e9;

struct OnScreen {
    uv: vec2<f32>,
    ahead: f32,
}

fn projected(position: vec4<f32>) -> OnScreen {
    let clip = globals.view_projection * position;
    return OnScreen(clip.xy / max(clip.w, 0.000001) * vec2<f32>(0.5, -0.5) + 0.5, clip.w);
}

fn pixel_of(uv: vec2<f32>) -> vec2<i32> {
    let size = vec2<f32>(reflection.width, reflection.height);
    return vec2<i32>(clamp(uv * size, vec2<f32>(0.0), size - 1.0));
}

fn scene_ahead(uv: vec2<f32>) -> f32 {
    let depth = textureLoad(scene_depth, pixel_of(uv), 0);
    if depth <= 0.0 {
        return NOTHING_M;
    }
    return reflection.near / depth;
}

fn scene_at(uv: vec2<f32>) -> vec3<f32> {
    return inverse_tone(textureLoad(scene_color, pixel_of(uv), 0).rgb);
}

fn is_on_screen(uv: vec2<f32>) -> bool {
    return all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0));
}

struct Hit {
    uv: vec2<f32>,
    travelled: f32,
    found: bool,
}

fn march(origin: vec3<f32>, ray: vec3<f32>) -> Hit {
    var before = 0.0;
    var travelled = 0.3 + 0.002 * length(origin);
    for (var index = 0; index < MARCH_STEPS; index += 1) {
        let at = projected(vec4<f32>(origin + ray * travelled, 1.0));
        if at.ahead <= reflection.near || !is_on_screen(at.uv) {
            break;
        }
        let behind = at.ahead - scene_ahead(at.uv);
        let thickness = (travelled - before) * 1.2 + 0.012 * at.ahead + 1.5;
        if behind > 0.0 && behind < thickness {
            var low = before;
            var high = travelled;
            for (var pass_index = 0; pass_index < REFINE_STEPS; pass_index += 1) {
                let middle = 0.5 * (low + high);
                let probe = projected(vec4<f32>(origin + ray * middle, 1.0));
                if probe.ahead > scene_ahead(probe.uv) {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            return Hit(projected(vec4<f32>(origin + ray * high, 1.0)).uv, high, true);
        }
        before = travelled;
        travelled = travelled * 1.17 + 0.2;
    }
    return Hit(vec2<f32>(0.0), 0.0, false);
}

fn sky_seen(ray: vec3<f32>, analytic: vec3<f32>) -> vec3<f32> {
    let at = projected(vec4<f32>(ray, 0.0));
    if at.ahead <= 0.0 {
        return analytic;
    }
    let uv = vec2<f32>(at.uv.x, max(at.uv.y, 0.004));
    if !is_on_screen(uv) || scene_ahead(uv) < NOTHING_M {
        return analytic;
    }
    let beyond = clamp(-at.uv.y * 2.0, 0.0, 1.0);
    let side = smoothstep(0.0, 0.05, min(uv.x, 1.0 - uv.x));
    return mix(analytic, scene_at(uv), side * (1.0 - beyond));
}

fn mirrored_scene(origin: vec3<f32>, shaded: Shaded) -> vec3<f32> {
    let hit = march(origin, shaded.ray);
    let analytic = reflected_sky(shaded.ray, normalize(globals.local_up.xyz), sqrt(shaded.variance));
    if !hit.found {
        return sky_seen(shaded.ray, analytic);
    }
    let distance = length(origin);
    let spread = 2.0 * sqrt(shaded.variance) * hit.travelled / (hit.travelled + distance);
    let reach = min(spread * globals.pixels_per_radian, 0.07 * reflection.height) / reflection.height;
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    for (var index = 0; index < BLUR_TAPS; index += 1) {
        let part = f32(index) / f32(BLUR_TAPS - 1) * 2.0 - 1.0;
        let uv = clamp(hit.uv + vec2<f32>(0.0, part * reach), vec2<f32>(0.0), vec2<f32>(1.0));
        if scene_ahead(uv) < distance * 0.9 {
            continue;
        }
        let weight = exp(-2.0 * part * part);
        sum += scene_at(uv) * weight;
        total += weight;
    }
    let color = select(scene_at(hit.uv), sum / max(total, 0.001), total > 0.0);
    let edge = smoothstep(0.0, 0.06, min(hit.uv.x, 1.0 - hit.uv.x)) * smoothstep(0.0, 0.03, hit.uv.y);
    return mix(sky_seen(shaded.ray, analytic), color, edge);
}

@fragment
fn reflect_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(input.clip.xy);
    var visible = 0.0;
    for (var index = 0; index < 4; index += 1) {
        if textureLoad(scene_depth, pixel, index) <= input.clip.z * 1.0005 {
            visible += 0.25;
        }
    }
    if visible <= 0.0 {
        discard;
        return vec4<f32>(0.0);
    }
    let shaded = shade_water(input);
    let weight = shaded.weight * visible * reflection.fade;
    if weight <= 0.0 {
        discard;
    }
    let original = textureLoad(scene_color, pixel, 0);
    let mirrored = mirrored_scene(input.view_position, shaded);
    let stored = inverse_tone(original.rgb);
    let brightness = vec3<f32>(0.2126, 0.7152, 0.0722);
    let taken = min(dot(shaded.sky * weight, brightness) / max(dot(stored, brightness), 1.0e-6), 1.0);
    return vec4<f32>(tone(stored * (1.0 - taken) + mirrored * weight), 1.0);
}
