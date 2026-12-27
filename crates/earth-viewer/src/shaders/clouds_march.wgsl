@group(0) @binding(8) var sky_transmittance_lut: texture_2d<f32>;
@group(0) @binding(9) var sky_multiple_lut: texture_2d<f32>;
@group(1) @binding(11) var scene_depth: texture_depth_multisampled_2d;
@group(1) @binding(12) var blue_map: texture_2d<f32>;

struct Ray {
    direction: vec3<f32>,
    rounded: vec3<f32>,
    squared: f32,
    along: f32,
    height: f32,
}

struct March {
    radiance: vec3<f32>,
    through: f32,
    distance: f32,
    weight: f32,
}

struct Marched {
    @location(0) color: vec4<f32>,
    @location(1) distance: f32,
}

const FARTHEST: f32 = 1.0e9;
const NOTHING: f32 = 1.0e7;
const LOWEST_GROUND: f32 = -450.0;
const LONGEST_SEGMENT: f32 = 350000.0;
const FAR_FOOTPRINT_M: f32 = 240.0;
const STRIDE: f32 = 2.8;
const MISSES_BEFORE_SKIPPING: u32 = 4u;

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn view_ray(uv: vec2<f32>) -> vec3<f32> {
    let screen = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    return normalize(
        globals.camera_forward
            + globals.camera_right * screen.x * globals.tan_half_width
            + globals.camera_up * screen.y * globals.tan_half_height,
    );
}

fn height_at(ray: Ray, distance: f32) -> f32 {
    let start = EARTH_RADIUS + ray.height;
    let change = 2.0 * ray.along * distance + ray.squared * distance * distance;
    return ray.height + change / (sqrt(max(start * start + change, 0.0)) + start);
}

fn crossings(ray: Ray, height: f32) -> vec2<f32> {
    let excess = (ray.height - height) * (2.0 * EARTH_RADIUS + ray.height + height);
    let inside = ray.along * ray.along - ray.squared * excess;
    if inside < 0.0 {
        return vec2<f32>(1.0, -1.0);
    }
    let larger = -(ray.along + select(-1.0, 1.0, ray.along >= 0.0) * sqrt(inside));
    let first = larger / ray.squared;
    let second = excess / larger;
    return vec2<f32>(min(first, second), max(first, second));
}

fn shell_segment(ray: Ray, bottom: f32, top: f32, scene: f32) -> vec2<f32> {
    let outer = crossings(ray, top);
    if outer.x > outer.y || outer.y <= 0.0 {
        return vec2<f32>(1.0, -1.0);
    }
    var start = max(outer.x, 0.0);
    var finish = outer.y;
    let inner = crossings(ray, bottom);
    if inner.x <= inner.y && inner.y > 0.0 {
        if inner.x > start {
            finish = inner.x;
        } else {
            start = max(start, inner.y);
        }
    }
    return vec2<f32>(start, min(min(finish, scene), start + LONGEST_SEGMENT));
}

fn far_weight(distance: f32, far: f32) -> f32 {
    return smoothstep(0.7 * far, far, distance);
}

fn march_layer(layer: u32, ray: Ray, light: Light, segment: vec2<f32>, jitter: f32, footprint_per_metre: f32, far: f32) -> March {
    var result = March(vec3<f32>(0.0), 1.0, 0.0, 0.0);
    let finish = min(segment.y, far);
    if finish <= segment.x {
        return result;
    }
    let budget = u32(select(44.0, 90.0, layer == LOW) * clouds.quality.x);
    let finest = select(110.0, 75.0, layer == LOW) / clouds.quality.x;
    let widest = (finish - segment.x) / 24.0;
    let which = select(1u, 0u, layer == LOW);
    var distance = segment.x;
    var place: Place;
    var sky: Sky;
    var read_at = -FARTHEST;
    var skipping = true;
    var stride = 0.0;
    var misses = 0u;
    var dense = 0u;
    var sun_depth = 0.0;
    var moon_depth = 0.0;
    for (var index = 0u; index < budget && distance < finish; index += 1u) {
        var step = clamp(min(distance * 0.021, widest), finest, 4000.0);
        step = max(step, (finish - distance) / f32(budget - index));
        let at = distance + jitter * step;
        let relative = ray.direction * at;
        if at - read_at > max(700.0, at * 0.02) {
            place = place_of(relative);
            sky = sky_at(place);
            read_at = at;
        }
        let height = height_at(ray, at);
        let footprint = at * footprint_per_metre;
        if skipping {
            if layer_extinction(layer, relative, place, sky, height, footprint, PROBE) <= 0.0 {
                stride = step * STRIDE;
                distance += stride;
                continue;
            }
            skipping = false;
            misses = 0u;
            if stride > 0.0 {
                distance = max(distance - stride + step, segment.x);
                continue;
            }
        }
        let detail = select(SHAPED, ERODED, clouds.quality.z > 0.5);
        let extinction = layer_extinction(layer, relative, place, sky, height, footprint, detail) * (1.0 - far_weight(at, far));
        distance += step;
        if extinction <= 1.0e-6 {
            misses += 1u;
            if misses >= MISSES_BEFORE_SKIPPING {
                skipping = true;
                stride = 0.0;
            }
            continue;
        }
        misses = 0u;
        let rise = (height - sky.base[which]) / max(sky.thickness[which], 100.0);
        let under = cloud_top - rise;
        if dense % 2u == 0u {
            single_phase = select(i32(jitter < clouds.flow[layer].z), -1, clouds.quality.x > 1.2);
            if dot(place.up, light.sun) > -0.2 {
                sun_depth = depth_toward(layer, light.sun, relative, place, sky, height, footprint);
            } else if light.is_moonlit {
                moon_depth = depth_toward(layer, light.moon, relative, place, sky, height, footprint);
            }
            single_phase = -1;
        }
        dense += 1u;
        let source = cloud_light(light, ray.direction, place.up, height, sun_depth, moon_depth, rise, under, sky.darkness);
        let kept = exp(-extinction * step);
        let share = result.through * (1.0 - kept);
        result.radiance += source * share;
        result.distance += at * share;
        result.weight += share;
        result.through *= kept;
        if result.through < 0.06 {
            result.radiance /= 1.0 - result.through;
            result.through = 0.0;
            break;
        }
    }
    return result;
}

fn far_sheet(layer: u32, ray: Ray, light: Light, scene: f32, footprint_per_metre: f32, far: f32) -> March {
    var result = March(vec3<f32>(0.0), 1.0, 0.0, 0.0);
    let which = select(1u, 0u, layer == LOW);
    var level = select(0.5 * (clouds.bounds.z + clouds.bounds.w), 0.5 * (clouds.bounds.x + clouds.bounds.y), layer == LOW);
    var distance = 0.0;
    var place: Place;
    var sky: Sky;
    for (var round = 0; round < 2; round += 1) {
        let hits = crossings(ray, level);
        if hits.x > hits.y || hits.y <= 0.0 {
            return result;
        }
        distance = select(hits.y, hits.x, hits.x > 0.0);
        if distance >= scene || far_weight(distance, far) <= 0.0 {
            return result;
        }
        place = place_of(ray.direction * distance);
        sky = sky_at(place);
        level = sky.base[which] + 0.35 * sky.thickness[which];
    }
    let data = sky.cover[which];
    if data < 0.02 {
        return result;
    }
    let relative = ray.direction * distance;
    let slope = abs(dot(ray.direction, place.up));
    let footprint = distance * footprint_per_metre / sqrt(max(slope, 0.04));
    let form = sky.form[which];
    let heaped = smoothstep(0.34, 0.66, form);
    var cover = low_cover(data, form);
    var thinning = mix(0.018, 0.05, heaped) * 0.25;
    var aspect = mix(0.1, 0.4, heaped);
    if layer == MIDDLE {
        cover = middle_cover(data, form);
        thinning = mix(0.03, 0.0035, form) * 0.5;
        aspect = 0.1;
    }
    let tangent = min(sqrt(max(1.0 - slope * slope, 0.0)) / max(slope, 0.02), 4.0);
    let seen = 1.0 - pow(max(1.0 - cover, 0.0), 1.0 + aspect * tangent * min(sky.thickness[which] / 1500.0, 1.0));
    var value = vec2<f32>(0.0);
    for (var phase = 0u; phase < 2u; phase += 1u) {
        if layer == LOW {
            let point = drifted(relative, place, sky.wind_low, LOW, phase);
            value[phase] = low_pattern(point, place.up, form, footprint, smoothstep(300.0, 2000.0, footprint));
        } else {
            let point = drifted(relative, place, sky.wind_middle, MIDDLE, phase);
            value[phase] = middle_pattern(point, place.up, form, footprint, smoothstep(200.0, 1200.0, footprint));
        }
    }
    let margin = quantile_sum(value.x, value.y, clouds.flow[layer].z) - (1.0 - seen);
    let edge = max(edge_width(footprint), 0.04 + footprint / 6000.0);
    let depth = thinning * sky.thickness[which] * (1.0 + sky.darkness);
    let core = saturate(margin / (0.45 * cover + 0.06));
    let body = mix(0.35, 1.0, smoothstep(0.0, 0.6, core));
    let alpha = smoothstep(-edge, edge, margin) * (1.0 - exp(-depth)) * body * far_weight(distance, far);
    if alpha <= 0.0 {
        return result;
    }
    let lit = min(depth, 4.0) * mix(0.05, 0.45, core);
    let source = cloud_light(light, ray.direction, place.up, level, lit, lit, mix(0.35, 0.8, core), 0.0, sky.darkness);
    return March(source * alpha, 1.0 - alpha, distance * alpha, alpha);
}

fn high_layer(ray: Ray, light: Light, scene: f32, footprint_per_metre: f32) -> March {
    var result = March(vec3<f32>(0.0), 1.0, 0.0, 0.0);
    var level = 10000.0;
    var distance = 0.0;
    var place: Place;
    var sky: Sky;
    for (var round = 0; round < 2; round += 1) {
        let hits = crossings(ray, level);
        if hits.x > hits.y || hits.y <= 0.0 {
            return result;
        }
        distance = select(hits.y, hits.x, hits.x > 0.0);
        place = place_of(ray.direction * distance);
        sky = sky_at(place);
        level = sky.base.z;
    }
    if distance >= scene || distance < 20.0 {
        return result;
    }
    let relative = ray.direction * distance;
    let slope = abs(dot(ray.direction, place.up));
    let footprint = distance * footprint_per_metre / sqrt(max(slope, 0.04));
    let depth = high_depth(relative, place, sky, footprint) / max(slope, 0.22);
    if depth <= 0.0 {
        return result;
    }
    let alpha = 1.0 - exp(-depth);
    let source = cloud_light(light, ray.direction, place.up, level, depth * 0.3, depth * 0.3, 0.8, 0.0, 0.0);
    return March(source * alpha, 1.0 - alpha, distance * alpha, alpha);
}

fn hazed(light: Light, ray: Ray, part: March) -> vec4<f32> {
    let alpha = 1.0 - part.through;
    if alpha <= 0.0 {
        return vec4<f32>(0.0);
    }
    let distance = part.distance / max(select(1.0, part.weight, part.weight > 0.0), 1.0e-6);
    return vec4<f32>(aerial(light, ray, part.radiance, alpha, distance), alpha);
}

fn over(front: vec4<f32>, back: vec4<f32>) -> vec4<f32> {
    return front + back * (1.0 - front.a);
}

fn mean_distance(part: March) -> f32 {
    if part.weight <= 0.004 {
        return NOTHING;
    }
    return part.distance / part.weight;
}

@fragment
fn fragment_main(@builtin(position) pixel: vec4<f32>) -> Marched {
    let marched = vec2<u32>(pixel.xy);
    let image = vec2<u32>(clouds.image.xy);
    let own = min(marched * 2u + vec2<u32>(clouds.frame.xy), image - 1u);
    let shaken = fract(vec2<f32>(0.754878, 0.569840) * clouds.frame.z + 0.5) - 0.5;
    let uv = (vec2<f32>(own) + 0.5 + shaken) / vec2<f32>(image);
    let size = textureDimensions(scene_depth);
    let full = min(vec2<u32>(uv * vec2<f32>(size)), size - 1u);
    let direction = view_ray(uv);
    let depth = textureLoad(scene_depth, full, 0);
    var scene = FARTHEST;
    if depth > 1.0e-12 {
        scene = clouds.world.w / depth / max(dot(direction, globals.camera_forward), 0.05);
    }
    let rounded = direction * ROUNDING;
    let ray = Ray(direction, rounded, dot(rounded, rounded), dot(clouds.eye.xyz, rounded), clouds.eye.w);
    let surface = crossings(ray, select(LOWEST_GROUND, clouds.world.y, clouds.world.z > 0.0));
    if surface.x <= surface.y && surface.x > 0.0 {
        scene = min(scene, surface.x);
    }
    let light = lighting();
    let blue = textureLoad(blue_map, marched % textureDimensions(blue_map), 0).x;
    let jitter = fract(blue + clouds.frame.z * 0.618034);
    let spread = clouds.quality.w / globals.pixels_per_radian;
    let far = max(FAR_FOOTPRINT_M / spread, 40000.0);

    var parts = array<vec4<f32>, 2>(vec4<f32>(0.0), vec4<f32>(0.0));
    var starts = vec2<f32>(FARTHEST);
    var nearest = NOTHING;
    for (var layer = 0u; layer < 2u; layer += 1u) {
        let bottom = select(clouds.bounds.z, clouds.bounds.x, layer == LOW);
        let top = select(clouds.bounds.w, clouds.bounds.y, layer == LOW);
        if top <= bottom {
            continue;
        }
        let segment = shell_segment(ray, bottom, top, scene);
        let near = march_layer(layer, ray, light, segment, jitter, spread, far);
        let sheet = far_sheet(layer, ray, light, scene, spread, far);
        parts[layer] = over(hazed(light, ray, near), hazed(light, ray, sheet));
        starts[layer] = select(FARTHEST, segment.x, segment.y > segment.x);
        nearest = min(nearest, min(mean_distance(near), mean_distance(sheet)));
    }
    var color = over(parts[0], parts[1]);
    if starts.y < starts.x {
        color = over(parts[1], parts[0]);
    }
    let high = high_layer(ray, light, scene, spread);
    let veil = hazed(light, ray, high);
    if veil.a > 0.0 && mean_distance(high) < nearest {
        color = over(veil, color);
    } else {
        color = over(color, veil);
    }
    nearest = min(nearest, mean_distance(high));
    return Marched(color, nearest);
}
