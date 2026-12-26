struct Light {
    sun: vec3<f32>,
    moon: vec3<f32>,
    moon_strength: f32,
    exposure: f32,
    physical: bool,
}

const SUN_GAIN: f32 = 0.74;
const AMBIENT_GAIN: f32 = 2.3;
const MOON_GAIN: f32 = 26.0;
const MOON_AMBIENT: f32 = 0.7;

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
        strength *= 0.5;
        reach *= 0.55;
        sharpness *= 0.55;
    }
    return total;
}

fn depth_toward(layer: u32, light: vec3<f32>, relative: vec3<f32>, place: Place, sky: Sky, height: f32, footprint: f32) -> f32 {
    let rise = dot(light, place.up);
    let count = u32(clouds.quality.y);
    var depth = 0.0;
    var from_distance = 0.0;
    var reach = select(60.0, 45.0, layer == LOW);
    for (var sample = 0u; sample < count; sample += 1u) {
        let step = reach - from_distance;
        let distance = from_distance + 0.5 * step;
        let level = height + rise * distance + distance * distance * (1.0 - rise * rise) / (2.0 * EARTH_RADIUS);
        depth += layer_extinction(layer, relative + light * distance, place, sky, level, footprint, select(OUTLINE, SHAPED, sample < 1u)) * step;
        from_distance = reach;
        reach *= 3.6;
        if depth > 20.0 {
            break;
        }
    }
    return depth;
}

fn cloud_light(light: Light, direction: vec3<f32>, up: vec3<f32>, height: f32, sun_depth: f32, moon_depth: f32, rise: f32, under: f32, darkness: f32) -> vec3<f32> {
    let radius = AIR_BOTTOM_KM + clamp(height, 2.0, 90000.0) / 1000.0;
    let sun_cosine = dot(up, light.sun);
    let sunlight = light_through_air(light, radius, sun_cosine);
    let open = mix(1.0, 0.4, smoothstep(0.02, 0.55, under));
    var radiance = sunlight * scattered(dot(direction, light.sun), sun_depth) * SUN_GAIN * mix(1.0, open, 0.45);
    radiance += sky_fill(light, radius, sun_cosine) * mix(0.25, 1.0, smoothstep(0.0, 0.8, rise)) * open;
    radiance += sunlight * max(sun_cosine, 0.0) * 0.012 * (1.0 - saturate(rise));
    if light.moon_strength > 0.0 {
        let moon_cosine = dot(up, light.moon);
        let moonlight = light_through_air(light, radius, moon_cosine) * AIR_MOON_TINT * light.moon_strength;
        radiance += moonlight * (scattered(dot(direction, light.moon), moon_depth) * MOON_GAIN + MOON_AMBIENT * open);
    }
    return radiance * (1.0 - 0.55 * darkness * (1.0 - 0.6 * saturate(rise)));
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
    for (var index = 1; index <= 8; index += 1) {
        let fraction = f32(index) / 8.0;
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
