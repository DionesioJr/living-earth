const SURFACE_BIAS_PIXELS: f32 = 1.5;
const WAVES_STOP_AT_ICE: f32 = 0.9;
const BANK_CLEARANCE_M: f32 = 0.4;
const SCATTER_PER_M: f32 = 0.33;
const TURBID_SCATTER_PER_M: f32 = 2.2;
const TURBID_DEPTH_M: f32 = 1.4;
const FOAM_COLOR: vec3<f32> = vec3<f32>(0.62, 0.66, 0.68);

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) texel: vec2<f32>,
    @location(1) up: vec3<f32>,
    @location(2) view_position: vec3<f32>,
    @location(3) near: f32,
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let local = local_position(input);
    let up = surface_up(input.tile_center, local);
    let position = input.tile_offset + (local + up * globals.sea_level);
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.clip.z *= 1.0 + SURFACE_BIAS_PIXELS / globals.pixels_per_radian;
    output.texel = texel_of(input.index);
    output.up = up;
    output.view_position = position;
    output.near = 0.0;
    return output;
}

fn shore_foam(depth: f32, surface: Surface) -> f32 {
    let height = ocean.north_height.w;
    let band = clamp(0.3 + 0.6 * height, 0.35, 1.6);
    let reach = depth + ((surface.patches - 1.0) * 0.25 + (surface.grain - 0.4) * 0.35) * band;
    let wash = 1.0 - smoothstep(0.0, 0.45 * band, reach);
    let phase = reach / band * 7.0 + ocean.motion.x * 1.2 + surface.patches * 2.0 + surface.swirl * 5.0;
    let breakers = smoothstep(0.55, 1.0, sin(phase)) * (1.0 - smoothstep(0.5 * band, 1.8 * band, reach));
    let strength = clamp(height / 0.6, 0.25, 1.0);
    let breakup = (0.3 + 0.9 * surface.grain) * (0.35 + 0.9 * surface.swirl);
    return clamp((wash + breakers * 0.45) * breakup * strength * 1.3, 0.0, 1.0);
}

fn sea_ice_light(up: vec3<f32>) -> vec3<f32> {
    if globals.uses_real_sun < 0.5 {
        return SEA_ICE_COLOR * ARTIFICIAL_LIGHT;
    }
    let elevation = dot(up, globals.sun_direction);
    return SEA_ICE_COLOR * mix(NIGHT_LIGHT, sunlight(elevation), day_amount(elevation));
}

struct Shaded {
    color: vec4<f32>,
    normal: vec3<f32>,
    ray: vec3<f32>,
    sky: vec3<f32>,
    weight: f32,
    variance: f32,
}

fn mirrored_ray(view_position: vec3<f32>, up: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let view = -normalize(view_position);
    let ray = reflect(-view, normal);
    return normalize(ray + up * max(0.015 - dot(ray, up), 0.0) * 1.4);
}

fn shade_water(input: VertexOutput) -> Shaded {
    let terrain = textureSample(surface_texture, surface_sampler, input.texel);
    let coast = coast_mask(input.texel);
    let water = water_at(input.texel);
    let place = warped_place(input.view_position);
    let place_dx = dpdx(place);
    let place_dy = dpdy(place);
    let up = normalize(input.up);
    let ice = snow_and_sea_ice(up).y;
    var surface = surface_of(place, place_dx, place_dy, 0);
    let around = region_water(input.view_position);
    let depth = globals.sea_level - terrain.z * globals.exaggeration;
    let bank = textureSampleLevel(water_texture, surface_sampler, cell_fraction(input.texel), 4.0).r;
    let distance = length(input.view_position);
    var shaded: Shaded;
    shaded.color = vec4<f32>(0.0);
    shaded.weight = 0.0;
    let at = cell_fraction(input.texel);
    let is_outside = any(at < vec2<f32>(-0.000001)) || any(at > vec2<f32>(1.000001));
    let radius = region.north.w;
    let from_eye = length(region_metres(input.view_position));
    if is_outside || (radius > 0.0 && (from_eye < radius) != (input.near > 0.5)) {
        return shaded;
    }
    let is_behind_bank = water.x + water.y <= 0.5 && depth < -BANK_CLEARANCE_M && bank > 0.02 && terrain.z < TIDAL_TOP_M;
    if is_tidal_water(water, terrain.z) || (is_behind_bank && globals.sea > 0.99) {
        let mirror = inland_mirror(RIVER_COLOR, up, input.view_position, place_dx, place_dy);
        shaded.color = vec4<f32>(with_haze(mirror.color, distance), 1.0);
        shaded.normal = mirror.normal;
        shaded.variance = mirror.variance;
        shaded.ray = mirrored_ray(input.view_position, up, mirror.normal);
        shaded.sky = reflected_sky(reflect(normalize(input.view_position), mirror.normal), up, sqrt(mirror.variance));
        shaded.weight = mirror.fresnel * exp(-distance * globals.air_extinction.g);
        return shaded;
    }
    let sea = smoothstep(0.25, 0.6, water.y);
    if depth <= 0.0 || sea <= 0.0 {
        return shaded;
    }
    let view = -input.view_position / max(distance, 0.001);
    let calm = 1.0 - step(WAVES_STOP_AT_ICE, ice);
    let rough = sea_roughness(input.view_position, around);
    let relief = wave_relief(input.view_position, around, radius);
    surface.variance *= rough * rough;
    let normal = wave_normal(up, (surface.slope * rough + relief.yz) * calm);
    let facing = max(dot(normal, view), max(dot(up, view), 0.02) * 0.5);
    let spread = sqrt(surface.variance);
    let fresnel = WATER_F0 + (1.0 - WATER_F0)
        * pow(1.0 - facing, 5.0 * exp(-2.69 * spread)) / (1.0 + 22.7 * pow(spread, 1.5));

    let shelf = mix(SHALLOW_SEA_COLOR, vec3<f32>(0.012, 0.095, 0.19), smoothstep(2.0, 60.0, depth));
    let usual = mix(shelf, vec3<f32>(0.006, 0.035, 0.11), smoothstep(100.0, 2500.0, depth));
    let body = water_body(usual, around);
    let lit_body = body * light_on_water(up) * (0.9 + 0.5 * dot(surface.slope, surface.slope));
    let scatter = mix(SCATTER_PER_M, TURBID_SCATTER_PER_M, around.turbidity);
    let offshore = smoothstep(0.72, 0.92, coast) * around.known;
    let optical = mix(depth, max(depth, TURBID_DEPTH_M), offshore);
    let cover = 1.0 - exp(-optical * scatter / max(dot(up, view), 0.3));
    let ray = reflect(-view, normal);
    let sky = reflected_sky(ray, up, spread);
    var color = fresnel * sky + (1.0 - fresnel) * cover * lit_body;
    var alpha = fresnel + (1.0 - fresnel) * cover;

    if globals.uses_real_sun > 0.5 {
        let sun_elevation = dot(up, globals.sun_direction);
        let warmth = mix(vec3<f32>(1.0, 0.55, 0.25), vec3<f32>(1.0, 0.93, 0.82), smoothstep(0.0, 0.30, sun_elevation));
        let sun = glitter(normal, view, globals.sun_direction, surface.variance)
            * smoothstep(-0.02, 0.05, sun_elevation);
        let moon = glitter(normal, view, globals.moon_direction, surface.variance)
            * smoothstep(-0.02, 0.10, dot(up, globals.moon_direction))
            * pow(globals.moon_light, 3.0) * (1.0 - day_amount(sun_elevation));
        color += warmth * min(sun * 1.5, 1.8) + MOON_COLOR * min(moon * 0.28, 0.55);
    }

    let crest = clamp((ocean.foam.x - surface.folding) / (0.7 * ocean.foam.y), 0.0, 1.0);
    let windy = smoothstep(3.5, 6.0, ocean.east_wind.w);
    let close = 1.0 - smoothstep(1500.0, 8000.0, distance);
    let whitecaps = mix(ocean.foam.z, crest * (0.35 + 0.9 * surface.grain), close) * windy * around.exposure;
    let breaking = shore_foam(depth * smoothstep(0.66, 0.82, coast), surface) * mix(0.6, 1.0, around.exposure);
    let reef = reef_foam(input.view_position, surface.grain) * close;
    let foam = clamp(max(max(whitecaps, breaking), reef), 0.0, 1.0) * ocean.foam.w * calm * 0.9;
    color = mix(color, FOAM_COLOR * light_on_water(up), foam);
    alpha = mix(alpha, 1.0, foam);

    color = mix(color, sea_ice_light(up) * alpha, ice);
    alpha = mix(alpha, 1.0, ice);
    let hazed = with_haze(color / max(alpha, 0.001), distance) * alpha;
    let shore = max(smoothstep(0.62, 0.74, coast), smoothstep(3.8, 6.0, depth));
    let edge = smoothstep(0.0, 0.12, optical) * shore * sea * globals.sea;
    shaded.color = vec4<f32>(hazed * edge, alpha * edge);
    shaded.normal = normal;
    shaded.variance = surface.variance;
    shaded.ray = mirrored_ray(input.view_position, up, normal);
    shaded.sky = sky;
    shaded.weight = fresnel * edge * (1.0 - foam) * (1.0 - ice) * exp(-distance * globals.air_extinction.g);
    return shaded;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let shaded = shade_water(input);
    if shaded.color.a <= 0.0 {
        discard;
    }
    return shaded.color;
}
