@group(0) @binding(8) var sky_transmittance_lut: texture_2d<f32>;
@group(0) @binding(9) var sky_multiple_lut: texture_2d<f32>;
@group(1) @binding(11) var scene_depth: texture_depth_multisampled_2d;

struct Ray {
    direction: vec3<f32>,
    rounded: vec3<f32>,
    squared: f32,
    along: f32,
    height: f32,
}

struct Light {
    sun: vec3<f32>,
    moon: vec3<f32>,
    moon_strength: f32,
    exposure: f32,
    physical: bool,
}

struct March {
    radiance: vec3<f32>,
    through: f32,
    distance: f32,
    weight: f32,
}

const FARTHEST: f32 = 1.0e9;
const LOWEST_GROUND: f32 = -450.0;
const LONGEST_SEGMENT: f32 = 350000.0;
const SUN_GAIN: f32 = 1.25;
const AMBIENT_GAIN: f32 = 3.6;
const MOON_GAIN: f32 = 3.0;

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

fn lighting() -> Light {
    let physical = globals.physical_sky > 0.5;
    var sun = globals.sun_direction;
    if globals.uses_real_sun < 0.5 {
        sun = globals.relief_light;
    }
    return Light(
        sun,
        globals.moon_direction,
        select(0.0, globals.moon_strength, physical),
        select(16.0, globals.sky_exposure, physical),
        physical,
    );
}

fn light_through_air(light: Light, radius: f32, cosine: f32) -> vec3<f32> {
    let horizon = -sqrt(max(1.0 - AIR_BOTTOM_KM * AIR_BOTTOM_KM / (radius * radius), 0.0));
    let lit = smoothstep(horizon - 0.012, horizon + 0.012, cosine);
    if !light.physical {
        return lit * mix(vec3<f32>(1.0, 0.45, 0.2), vec3<f32>(1.0), smoothstep(0.0, 0.3, cosine));
    }
    return lit * textureSampleLevel(sky_transmittance_lut, sky_view_sampler, air_transmittance_uv(radius, cosine), 0.0).rgb;
}

fn sky_fill(light: Light, radius: f32, cosine: f32) -> vec3<f32> {
    if !light.physical {
        return vec3<f32>(0.012, 0.017, 0.028) * smoothstep(-0.1, 0.2, cosine);
    }
    return textureSampleLevel(sky_multiple_lut, sky_view_sampler, air_multiple_uv(radius, cosine), 0.0).rgb * AMBIENT_GAIN;
}

fn lobe(cosine: f32, g: f32) -> f32 {
    return (1.0 - g * g) / (4.0 * AIR_PI * pow(1.0 + g * g - 2.0 * g * cosine, 1.5));
}

fn scattered(cosine: f32, depth: f32) -> f32 {
    var total = 0.0;
    var strength = 1.0;
    var reach = 1.0;
    var sharpness = 1.0;
    for (var octave = 0; octave < 4; octave += 1) {
        let phase = mix(lobe(cosine, 0.8 * sharpness), lobe(cosine, -0.3 * sharpness), 0.3);
        total += strength * exp(-depth * reach) * max(phase, 0.0);
        strength *= 0.55;
        reach *= 0.45;
        sharpness *= 0.55;
    }
    return total;
}

fn depth_toward(layer: u32, light: vec3<f32>, relative: vec3<f32>, place: Place, sky: Sky, height: f32, footprint: f32) -> f32 {
    let rise = dot(light, place.up);
    let count = u32(clouds.quality.y);
    var depth = 0.0;
    var from_distance = 0.0;
    var reach = select(60.0, 40.0, layer == LOW);
    for (var sample = 0u; sample < count; sample += 1u) {
        let step = reach - from_distance;
        let distance = from_distance + 0.5 * step;
        let level = height + rise * distance + distance * distance * (1.0 - rise * rise) / (2.0 * EARTH_RADIUS);
        depth += layer_extinction(layer, relative + light * distance, place, sky, level, footprint, select(OUTLINE, SHAPED, sample < 2u)) * step;
        from_distance = reach;
        reach *= 2.3;
        if depth > 25.0 {
            break;
        }
    }
    return depth;
}

fn cloud_light(light: Light, direction: vec3<f32>, up: vec3<f32>, height: f32, sun_depth: f32, moon_depth: f32, rise: f32, darkness: f32) -> vec3<f32> {
    let radius = AIR_BOTTOM_KM + clamp(height, 2.0, 90000.0) / 1000.0;
    let sun_cosine = dot(up, light.sun);
    let sunlight = light_through_air(light, radius, sun_cosine);
    var radiance = sunlight * scattered(dot(direction, light.sun), sun_depth) * SUN_GAIN;
    radiance += sky_fill(light, radius, sun_cosine) * mix(0.22, 1.0, smoothstep(0.0, 0.8, rise));
    radiance += sunlight * max(sun_cosine, 0.0) * 0.012 * (1.0 - saturate(rise));
    if light.moon_strength > 0.0 {
        let moon_cosine = dot(up, light.moon);
        let moonlight = light_through_air(light, radius, moon_cosine) * AIR_MOON_TINT * light.moon_strength;
        radiance += moonlight * (scattered(dot(direction, light.moon), moon_depth) * MOON_GAIN + 0.05);
    }
    return radiance * (1.0 - 0.55 * darkness * (1.0 - 0.6 * saturate(rise)));
}

fn march_layer(layer: u32, ray: Ray, light: Light, segment: vec2<f32>, jitter: f32, footprint_per_metre: f32) -> March {
    var result = March(vec3<f32>(0.0), 1.0, 0.0, 0.0);
    if segment.y <= segment.x {
        return result;
    }
    let budget = u32(select(90.0, 180.0, layer == LOW) * clouds.quality.x);
    let finest = select(90.0, 60.0, layer == LOW) / clouds.quality.x;
    let span = segment.y - segment.x;
    var distance = segment.x;
    var first = true;
    var place: Place;
    var sky: Sky;
    var read_at = -FARTHEST;
    var empty = 0u;
    for (var index = 0u; index < budget && distance < segment.y; index += 1u) {
        var step = clamp(min(distance * 0.016, span / 20.0), finest, 4000.0) / min(clouds.quality.x, 1.0);
        step = max(step, (segment.y - distance) / f32(budget - index));
        if first {
            distance += jitter * step;
            first = false;
        }
        let relative = ray.direction * distance;
        if distance - read_at > max(700.0, distance * 0.02) {
            place = place_of(relative);
            sky = sky_at(place);
            read_at = distance;
        }
        let height = height_at(ray, distance);
        let footprint = distance * footprint_per_metre;
        let extinction = layer_extinction(layer, relative, place, sky, height, footprint, select(SHAPED, ERODED, clouds.quality.z > 0.5));
        if extinction > 1.0e-6 {
            let which = select(1u, 0u, layer == LOW);
            let rise = (height - sky.base[which]) / max(sky.thickness[which], 100.0);
            var sun_depth = 0.0;
            var moon_depth = 0.0;
            if dot(place.up, light.sun) > -0.2 {
                sun_depth = depth_toward(layer, light.sun, relative, place, sky, height, footprint);
            } else if light.moon_strength > 0.0 {
                moon_depth = depth_toward(layer, light.moon, relative, place, sky, height, footprint);
            }
            let source = cloud_light(light, ray.direction, place.up, height, sun_depth, moon_depth, rise, sky.darkness);
            let kept = exp(-extinction * step);
            let share = result.through * (1.0 - kept);
            result.radiance += source * share;
            result.distance += distance * share;
            result.weight += share;
            result.through *= kept;
            if result.through < 0.02 {
                result.through = 0.0;
                break;
            }
            distance += step;
            empty = 0u;
        } else {
            empty += 1u;
            distance += step * select(1.1, 1.5, empty > 8u);
        }
    }
    return result;
}

fn air_between(ray: Ray, distance: f32) -> vec3<f32> {
    let top = crossings(ray, (AIR_TOP_KM - AIR_BOTTOM_KM) * 1000.0);
    let start = clamp(top.x, 0.0, distance);
    let finish = clamp(top.y, 0.0, distance);
    if top.x > top.y || finish <= start {
        return vec3<f32>(1.0);
    }
    var depth = vec3<f32>(0.0);
    var before = 0.0;
    for (var index = 1; index <= 10; index += 1) {
        let fraction = f32(index) / 10.0;
        var shaped = fraction * fraction;
        if ray.along < 0.0 && start > 0.0 {
            shaped = 1.0 - (1.0 - fraction) * (1.0 - fraction);
        }
        let reach = (finish - start) * shaped;
        let middle = start + 0.5 * (before + reach);
        depth += air_medium(height_at(ray, middle) / 1000.0).extinction * (reach - before) / 1000.0;
        before = reach;
    }
    return exp(-depth);
}

fn aerial(light: Light, ray: Ray, radiance: vec3<f32>, alpha: f32, distance: f32) -> vec3<f32> {
    let color = air_tone(radiance / max(alpha, 1.0e-4), light.exposure);
    let night = air_night(0.5, dot(globals.local_up, light.sun));
    if !light.physical {
        return mix(globals.haze_color, color + night, exp(-distance * globals.haze_density)) * alpha;
    }
    let through = air_between(ray, distance);
    let day = smoothstep(-0.1, 0.25, dot(globals.local_up, light.sun));
    let veil = mix(sky_radiance(ray.direction), air_tone(vec3<f32>(0.010, 0.022, 0.050) * day, light.exposure), globals.space_weight);
    return ((color + night) * through + veil * (vec3<f32>(1.0) - through)) * alpha;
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
    let source = cloud_light(light, ray.direction, place.up, level, depth * 0.3, depth * 0.3, 0.8, 0.0);
    result.radiance = source * alpha;
    result.through = 1.0 - alpha;
    result.distance = distance;
    result.weight = alpha;
    return result;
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

@fragment
fn fragment_main(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let shrink = u32(clouds.quality.w);
    let size = textureDimensions(scene_depth);
    let full = min(vec2<u32>(pixel.xy) * shrink + shrink / 2u, size - 1u);
    let direction = view_ray((vec2<f32>(full) + 0.5) / vec2<f32>(size));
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
    let jitter = fract(52.9829189 * fract(dot(pixel.xy, vec2<f32>(0.06711056, 0.00583715))));
    let spread = f32(shrink) / globals.pixels_per_radian;

    var low = March(vec3<f32>(0.0), 1.0, 0.0, 0.0);
    var middle = low;
    var low_start = FARTHEST;
    var middle_start = FARTHEST;
    if clouds.bounds.y > clouds.bounds.x {
        let segment = shell_segment(ray, clouds.bounds.x, clouds.bounds.y, scene);
        low = march_layer(LOW, ray, light, segment, jitter, spread);
        low_start = segment.x;
    }
    if clouds.bounds.w > clouds.bounds.z {
        let segment = shell_segment(ray, clouds.bounds.z, clouds.bounds.w, scene);
        middle = march_layer(MIDDLE, ray, light, segment, jitter, spread);
        middle_start = segment.x;
    }
    var color = hazed(light, ray, low);
    let other = hazed(light, ray, middle);
    if low_start <= middle_start {
        color = over(color, other);
    } else {
        color = over(other, color);
    }
    let high = high_layer(ray, light, scene, 1.0 / globals.pixels_per_radian);
    let veil = hazed(light, ray, high);
    let nearest = min(select(FARTHEST, low.distance / max(low.weight, 1.0e-6), low.weight > 0.0),
        select(FARTHEST, middle.distance / max(middle.weight, 1.0e-6), middle.weight > 0.0));
    if veil.a > 0.0 && high.distance < nearest {
        return over(veil, color);
    }
    return over(color, veil);
}
