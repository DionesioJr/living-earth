struct Light {
    sun: vec3<f32>,
    moon: vec3<f32>,
    is_moonlit: bool,
    physical: bool,
}

const SUN_GAIN: f32 = 2.0;
const SHADED_TINT: vec3<f32> = vec3<f32>(0.9, 1.0, 0.97);
const DIFFUSED_SHARE: f32 = 0.6;
const DIFFUSED_LOSS: f32 = 0.105;
const CLOUD_GROUND_BOUNCE: f32 = 0.036;

fn lighting() -> Light {
    return Light(
        light_direction(),
        globals.moon_direction,
        globals.uses_real_sun > 0.5 && any(globals.moon_beam_top > vec3<f32>(0.0)),
        globals.physical_sky > 0.5,
    );
}

fn light_through_air(light: Light, radius: f32, cosine: f32) -> vec3<f32> {
    let horizon = -sqrt(max(1.0 - AIR_BOTTOM_KM * AIR_BOTTOM_KM / (radius * radius), 0.0));
    let lit = smoothstep(horizon - 0.012, horizon + 0.012, cosine);
    if !light.physical {
        return lit * sky_row(cosine).sun;
    }
    return lit * textureSampleLevel(sky_transmittance_lut, sky_view_sampler, air_transmittance_uv(radius, cosine), 0.0).rgb;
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
    return total + DIFFUSED_SHARE / (4.0 * AIR_PI * (1.0 + DIFFUSED_LOSS * depth));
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
    let skylight = sky_light(up, up) * PER_PI;
    let paled = vec3<f32>(dot(skylight, vec3<f32>(0.2126, 0.7152, 0.0722)));
    radiance += mix(skylight, paled, mix(0.95, 0.55, saturate(rise))) * mix(0.25, 1.0, smoothstep(0.0, 0.8, rise)) * open;
    radiance += sunlight * max(sun_cosine, 0.0) * CLOUD_GROUND_BOUNCE * (1.0 - saturate(rise));
    if light.is_moonlit {
        let moonlight = light_through_air(light, radius, dot(up, light.moon)) * globals.moon_beam_top;
        radiance += moonlight * scattered(dot(direction, light.moon), moon_depth) * SUN_GAIN;
    }
    radiance *= mix(SHADED_TINT, vec3<f32>(1.0), smoothstep(0.1, 0.9, rise));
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

const SPACE_VEIL: vec3<f32> = vec3<f32>(0.030, 0.066, 0.150);

fn aerial(light: Light, ray: Ray, radiance: vec3<f32>, alpha: f32, distance: f32) -> vec3<f32> {
    let color = radiance / max(alpha, 1.0e-4);
    if !light.physical {
        return tone(mix(globals.haze_color, color, exp(-distance * globals.haze_density))) * alpha;
    }
    let through = air_between(ray, distance);
    let day = smoothstep(-0.1, 0.25, dot(globals.local_up, light.sun));
    let veil = mix(sky_radiance(ray.direction), SPACE_VEIL * day, globals.space_weight);
    return tone(color * through + veil * (vec3<f32>(1.0) - through)) * alpha;
}
