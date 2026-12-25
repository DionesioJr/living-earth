@group(0) @binding(8) var sky_transmittance_lut: texture_2d<f32>;
@group(0) @binding(9) var sky_multiple_lut: texture_2d<f32>;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) screen: vec2<f32>,
    @location(1) @interpolate(flat) from_above: u32,
}

struct FragmentOutput {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

const FARTHEST_DEPTH: f32 = 1.0e-30;
const SPACE_COLOR: vec3<f32> = vec3<f32>(0.0015, 0.002, 0.004);
const EARTH_RADIUS_IN_MOON_DISTANCES: f32 = 0.0166;
const EARTH_AXIS_RATIO: f32 = 1.0033641;
const ABOVE_THE_AIR_KM: f32 = 95.0;
const VEIL_OVER_GROUND: f32 = 0.2;

@vertex
fn vertex_main(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) instance: u32,
) -> VertexOutput {
    let screen = vec2<f32>(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0);
    var output: VertexOutput;
    output.clip = vec4<f32>(screen, FARTHEST_DEPTH, 1.0);
    output.screen = screen;
    output.from_above = instance;
    return output;
}

fn sunset_glow(ray: vec3<f32>, elevation: f32, sun_elevation: f32) -> vec3<f32> {
    let strength = smoothstep(-0.24, -0.02, sun_elevation) * (1.0 - smoothstep(0.05, 0.35, sun_elevation));
    let toward_sun = 0.5 + 0.5 * dot(ray, globals.sun_direction);
    let squared = toward_sun * toward_sun;
    let red = vec3<f32>(0.62, 0.17, 0.035) * exp(-elevation * 9.0);
    let gold = vec3<f32>(0.42, 0.24, 0.07) * exp(-elevation * 3.5) * toward_sun;
    return (red + gold) * strength * squared * squared;
}

fn sun_halo(ray: vec3<f32>) -> vec3<f32> {
    let falloff = log2(max(dot(ray, globals.sun_direction), 0.001));
    let wide = exp2(24.0 * falloff) * 0.10;
    let narrow = exp2(600.0 * falloff) * 0.45;
    return vec3<f32>(1.0, 0.92, 0.78) * (wide + narrow) * globals.daylight;
}

fn moon_halo(ray: vec3<f32>) -> vec3<f32> {
    let from_eye = normalize(globals.moon_direction - globals.local_up * EARTH_RADIUS_IN_MOON_DISTANCES);
    let falloff = log2(max(dot(ray, from_eye), 0.001));
    let glow = exp2(60.0 * falloff) * 0.012 + exp2(1500.0 * falloff) * 0.05;
    let risen = smoothstep(-0.02, 0.10, dot(from_eye, globals.local_up));
    let brightness = pow(globals.moon_light, 3.0) * risen;
    return vec3<f32>(0.80, 0.90, 1.0) * glow * brightness * (1.0 - globals.daylight);
}

fn screen_noise(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
}

fn sun_through_air(cosine: f32) -> vec3<f32> {
    let radius = min(globals.view_radius, AIR_TOP_KM);
    let horizon = -sqrt(max(1.0 - AIR_BOTTOM_KM * AIR_BOTTOM_KM / (radius * radius), 0.0));
    let lit = smoothstep(horizon - 0.01, horizon + 0.01, cosine);
    return lit * textureSampleLevel(sky_transmittance_lut, sky_view_sampler, air_transmittance_uv(radius, cosine), 0.0).rgb;
}

fn air_from_above(ray: vec3<f32>) -> FragmentOutput {
    var output = FragmentOutput(vec4<f32>(0.0), 0.0);
    let origin = globals.planet_eye;
    let direction = normalize(ray * vec3<f32>(1.0, 1.0, EARTH_AXIS_RATIO));
    let top = air_sphere(origin, direction, AIR_TOP_KM);
    if top.x > top.y || top.y <= 0.0 {
        return output;
    }
    let ground = air_sphere(origin, direction, AIR_BOTTOM_KM);
    let hits_ground = ground.x <= ground.y && ground.x > 0.0;
    var weight = globals.space_weight;
    if !hits_ground {
        weight = step(AIR_BOTTOM_KM + ABOVE_THE_AIR_KM, length(origin));
    }
    if weight <= 0.0 {
        return output;
    }
    let start = max(top.x, 0.0);
    let span = select(top.y, ground.x, hits_ground) - start;
    let cosine = dot(direction, globals.sky_sun);
    let rayleigh = air_rayleigh_phase(cosine);
    let mie = air_mie_phase(cosine);
    let steps = u32(globals.sky_steps);
    var through = vec3<f32>(1.0);
    var radiance = vec3<f32>(0.0);
    var before = 0.0;
    for (var index = 0u; index < steps; index += 1u) {
        var fraction = f32(index + 1u) / f32(steps);
        if hits_ground {
            fraction = 1.0 - (1.0 - fraction) * (1.0 - fraction);
        }
        let finish = span * fraction;
        let length_km = finish - before;
        let point = origin + direction * (start + before + 0.5 * length_km);
        before = finish;
        let radius = length(point);
        let medium = air_medium(radius - AIR_BOTTOM_KM);
        let sun_cosine = dot(point / radius, globals.sky_sun);
        let shadow_edge = -sqrt(max(1.0 - AIR_BOTTOM_KM * AIR_BOTTOM_KM / (radius * radius), 0.0));
        let direct = smoothstep(shadow_edge - 0.01, shadow_edge + 0.01, sun_cosine)
            * textureSampleLevel(sky_transmittance_lut, sky_view_sampler, air_transmittance_uv(radius, sun_cosine), 0.0).rgb;
        let multiple = textureSampleLevel(sky_multiple_lut, sky_view_sampler, air_multiple_uv(radius, sun_cosine), 0.0).rgb;
        let source = direct * (medium.rayleigh * rayleigh + vec3<f32>(medium.mie * mie))
            + multiple * (medium.rayleigh + vec3<f32>(medium.mie));
        let kept = exp(-medium.extinction * length_km);
        radiance += through * source * (1.0 - kept) / medium.extinction;
        through *= kept;
    }
    let hidden = 1.0 - dot(through, vec3<f32>(1.0 / 3.0));
    var exposure = globals.sky_exposure;
    if hits_ground {
        let incidence = max(-dot(direction, normalize(origin + direction * ground.x)), 0.0);
        exposure *= mix(1.0, VEIL_OVER_GROUND, sqrt(incidence));
    }
    output.color = vec4<f32>(air_tone(radiance, exposure), hidden) * weight;
    let ahead = start * max(dot(ray, globals.camera_forward), 0.01) * 1000.0;
    output.depth = min(globals.view_projection[3].z / max(ahead, 0.001), 1.0);
    return output;
}

fn painted_sky(ray: vec3<f32>) -> vec3<f32> {
    let elevation = clamp(dot(ray, globals.local_up), 0.0, 1.0);
    let zenith = vec3<f32>(0.06, 0.19, 0.50) * mix(0.012, 1.0, globals.daylight);
    let low = 1.0 - elevation;
    var color = mix(zenith, globals.haze_color, low * low * low * low * low);
    if globals.uses_real_sun > 0.5 {
        let sun_elevation = dot(globals.sun_direction, globals.local_up);
        if sun_elevation > -0.24 && sun_elevation < 0.35 {
            color += sunset_glow(ray, elevation, sun_elevation);
        }
        if globals.daylight > 0.0 {
            color += sun_halo(ray);
        }
    }
    return color;
}

fn physical_sky(ray: vec3<f32>) -> vec3<f32> {
    var color = sky_radiance(ray);
    let toward_sun = dot(ray, globals.sky_sun);
    if globals.uses_real_sun > 0.5 && toward_sun > 0.99 {
        let narrow = pow(toward_sun, 600.0) * 0.45;
        color += sun_through_air(dot(globals.sky_sun, globals.local_up)) * narrow;
    }
    return color;
}

@fragment
fn fragment_main(input: VertexOutput) -> FragmentOutput {
    let ray = normalize(
        globals.camera_forward
            + globals.camera_right * input.screen.x * globals.tan_half_width
            + globals.camera_up * input.screen.y * globals.tan_half_height,
    );
    let noise = screen_noise(input.clip.xy);
    if input.from_above == 1u {
        var output = air_from_above(ray);
        output.color += vec4<f32>(output.color.rgb * 0.006 * noise, 0.0);
        return output;
    }
    let physical = globals.physical_sky > 0.5;
    if physical && globals.view_radius >= AIR_BOTTOM_KM + ABOVE_THE_AIR_KM {
        return FragmentOutput(vec4<f32>(SPACE_COLOR, 1.0), FARTHEST_DEPTH);
    }
    var color: vec3<f32>;
    if physical {
        color = physical_sky(ray);
    } else {
        color = painted_sky(ray);
    }
    if globals.uses_real_sun > 0.5 && globals.daylight < 1.0 {
        color += moon_halo(ray);
    }
    color += (0.0003 + 0.006 * color) * noise;
    if physical {
        return FragmentOutput(vec4<f32>(max(color, SPACE_COLOR), 1.0), FARTHEST_DEPTH);
    }
    return FragmentOutput(vec4<f32>(mix(SPACE_COLOR, color, globals.sky), 1.0), FARTHEST_DEPTH);
}
