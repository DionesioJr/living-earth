@group(1) @binding(4) var facade_albedo: texture_2d_array<f32>;
@group(1) @binding(5) var facade_grain: texture_2d_array<f32>;

const CONCRETE: i32 = 5;
const WOOD: i32 = 6;

struct Sky {
    ambient: vec3<f32>,
    sunny: vec3<f32>,
    towards: vec3<f32>,
    day: f32,
    lights: f32,
}

struct Grain {
    albedo: vec3<f32>,
    slope: vec2<f32>,
    roughness: f32,
    occlusion: f32,
}

struct Lit {
    position: vec3<f32>,
    normal: vec3<f32>,
    up: vec3<f32>,
    along: vec3<f32>,
    view: vec3<f32>,
    distance: f32,
    footprint: vec2<f32>,
    blocked: f32,
    shut: f32,
    shadow_at: vec3<f32>,
    rich: f32,
}

fn sky_at(normal: vec3<f32>, up: vec3<f32>) -> Sky {
    var sky = Sky(vec3<f32>(0.55), vec3<f32>(0.65 * max(dot(normal, globals.relief_light), 0.0)), globals.relief_light, 1.0, 0.0);
    if globals.uses_real_sun > 0.5 {
        let elevation = dot(up, globals.sun_direction);
        sky.day = smoothstep(-0.10, 0.10, elevation);
        sky.lights = 1.0 - smoothstep(-0.04, 0.12, elevation);
        let warmth = mix(vec3<f32>(1.0, 0.74, 0.52), vec3<f32>(1.0), smoothstep(0.0, 0.30, elevation));
        let direct = max(dot(normal, globals.sun_direction), 0.0) * smoothstep(-0.02, 0.05, elevation);
        let sky_view = 0.75 + 0.25 * dot(normal, up);
        sky.ambient = mix(vec3<f32>(0.065, 0.085, 0.16) * sky_view, warmth * 0.45 * sky_view, sky.day);
        sky.sunny = warmth * 0.85 * direct * sky.day;
        sky.towards = globals.sun_direction;
    }
    return sky;
}

fn wall_of(at: vec2<f32>, footprint: vec2<f32>, length_m: f32, height_m: f32, data: u32, id: u32, color: vec4<f32>, ray: vec3<f32>, lights: f32) -> Wall {
    var wall: Wall;
    wall.at = at;
    wall.footprint = footprint;
    wall.kind = data & 7u;
    wall.data = data;
    wall.length_m = length_m;
    wall.height_m = height_m;
    wall.floor_m = height_m / f32(max((data >> 3u) & 127u, 1u));
    wall.style = (data >> 3u) & 63u;
    wall.seed = hashed(select(data >> 10u, data >> 9u, wall.kind == DESCRIBED) + wall.kind * 128u);
    wall.id = id;
    wall.has_real_color = color.a;
    wall.lights = lights;
    wall.base = mix(palette(wall.kind, chance(wall.seed, 9u)), color.rgb, color.a);
    wall.ray = ray;
    return wall;
}

fn base_paint(wall: Wall) -> vec3<f32> {
    if wall.kind != DESCRIBED {
        return wall.base;
    }
    let flags = u32(facade_styles[wall.style].shape.w);
    if (flags & VARIES_PAINT) != 0u {
        return mix(old_paint(chance(wall.seed, 90u)), wall.base, wall.has_real_color);
    }
    return facade_styles[wall.style].wall.rgb;
}

fn painted_surface(wall: Wall) -> Surface {
    var surface = facade(wall);
    if facade_settings.level > 0.5 {
        surface.reflectivity = max(surface.reflectivity, 0.36);
    }
    return surface;
}

fn material_of(surface: Surface, wall: Wall) -> vec2<f32> {
    let tower = wall.kind == BALCONY_TOWER || wall.kind == RIBBON_TOWER;
    if tower && surface.material == PLASTER && chance(wall.seed, 95u) > 0.68 {
        return vec2<f32>(f32(CONCRETE), 3.0);
    }
    if wall.kind == SHED && surface.material == METAL_SHEET && chance(wall.seed, 96u) > 0.55 {
        return vec2<f32>(f32(CONCRETE), 3.0);
    }
    return vec2<f32>(f32(surface.material), surface.material_m);
}

fn layer_of(material: i32) -> i32 {
    if material == CONCRETE {
        return 4;
    }
    if material == WOOD {
        return 5;
    }
    return material;
}

fn value_noise(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let part = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), at - cell);
    let key = vec2<u32>(vec2<i32>(cell) + 32768);
    let row = hashed(key.y);
    let next = hashed(key.y + 1u);
    let low = mix(chance(row, key.x), chance(row, key.x + 1u), part.x);
    let high = mix(chance(next, key.x), chance(next, key.x + 1u), part.x);
    return mix(low, high, part.y);
}

fn sampled(layer: i32, uv: vec2<f32>, gradient: vec2<f32>) -> Grain {
    let across = vec2<f32>(gradient.x, 0.0);
    let down = vec2<f32>(0.0, gradient.y);
    let albedo = textureSampleGrad(facade_albedo, facade_sampler, uv, layer, across, down).rgb;
    let grain = textureSampleGrad(facade_grain, facade_sampler, uv, layer, across, down);
    return Grain(albedo * 2.0, grain.xy * 2.0 - 1.0, grain.z, grain.w);
}

fn grain_at(material: i32, at: vec2<f32>, size_m: f32, footprint: vec2<f32>) -> Grain {
    let layer = layer_of(material);
    let uv = at * vec2<f32>(1.0, -1.0) / size_m;
    let gradient = footprint / size_m;
    var first = sampled(layer, uv, gradient);
    if material != SMALL_TILES && material != BRICK && material != METAL_SHEET {
        let second = sampled(layer, uv * 0.731 + vec2<f32>(0.37, 0.61), gradient * 0.731);
        let share = smoothstep(0.35, 0.65, value_noise(at * 0.55));
        first = Grain(
            mix(first.albedo, second.albedo, share),
            mix(first.slope, second.slope, share),
            mix(first.roughness, second.roughness, share),
            mix(first.occlusion, second.occlusion, share),
        );
    }
    first.albedo *= 0.90 + 0.2 * value_noise(at * 0.23 + 7.0);
    return first;
}

fn weathered(albedo: vec3<f32>, material: i32, wall: Wall) -> vec3<f32> {
    let x = wall.at.x;
    let y = wall.at.y;
    var color = albedo;
    let soft = 1.0 - smoothstep(0.08, 0.3, wall.footprint.x);
    if material == CONCRETE {
        let joint = max(repeated(x, 0.0, 0.014, 2.4, wall.footprint.x), repeated(y, 0.0, 0.014, 1.2, wall.footprint.y));
        let holes = repeated(x, 0.58, 0.04, 1.2, wall.footprint.x) * repeated(y, 0.28, 0.04, 0.6, wall.footprint.y);
        color *= 1.0 - 0.35 * joint - 0.45 * holes;
    }
    if wall.kind == GLASS_OFFICE {
        return color;
    }
    let age = 0.35 + 0.65 * chance(wall.seed, 97u);
    let thread = smoothstep(0.42, 0.85, value_noise(vec2<f32>(x * 7.0, y * 0.35)));
    let wide = value_noise(vec2<f32>(x * 1.3, y * 0.2) + 31.0);
    let storey = max(wall.floor_m, 2.4);
    let under_sill = smoothstep(0.02, 0.30, fract(y / storey)) * (1.0 - smoothstep(0.30, 0.34, fract(y / storey)));
    let under_roof = smoothstep(wall.height_m - 1.6, wall.height_m - 0.1, y) * step(y, wall.height_m);
    let splash = 1.0 - smoothstep(0.1, 0.9 + wide, y);
    let patches = smoothstep(0.55, 0.9, value_noise(vec2<f32>(x * 0.45, y * 0.6) + 11.0));
    let dirt = (thread * (0.85 * under_roof + 0.62 * under_sill) + 0.3 * wide * under_roof + 0.14 * patches) * soft + 0.32 * splash * wide;
    return color * mix(vec3<f32>(1.0), vec3<f32>(0.56, 0.54, 0.50), clamp(dirt * age, 0.0, 0.8));
}

fn lit_wall(surface: Surface, wall: Wall, lit: Lit) -> vec3<f32> {
    let kind = material_of(surface, wall);
    let material = i32(kind.x);
    let size = select(surface.material_m, kind.y, lit.rich > 0.0);
    let scale = 1.0 / size;
    let flat_grain = textureSampleGrad(
        facade_materials,
        facade_sampler,
        wall.at * vec2<f32>(scale, -scale),
        surface.material,
        vec2<f32>(lit.footprint.x * scale, 0.0),
        vec2<f32>(0.0, lit.footprint.y * scale),
    ).r;
    var albedo = surface.albedo;
    if surface.material == PAINTED_TILES {
        albedo = mix(vec3<f32>(0.04, 0.10, 0.32), vec3<f32>(0.70, 0.72, 0.70), flat_grain);
    }
    var normal = lit.normal;
    var roughness = 0.9;
    var shade = 1.0;
    if surface.material != PAINTED_TILES {
        var simple = albedo * (1.0 + (flat_grain - 0.5) * 0.7);
        if lit.rich > 0.0 {
            let grain = grain_at(material, wall.at, size, lit.footprint);
            var rich = albedo * grain.albedo;
            rich = weathered(rich, material, wall);
            simple = mix(simple, rich, lit.rich);
            let strength = select(1.0, 1.6, material == BRICK || material == METAL_SHEET) * lit.rich;
            let slope = grain.slope * strength;
            normal = normalize(lit.normal + lit.along * slope.x + lit.up * slope.y);
            roughness = mix(0.9, grain.roughness, lit.rich);
            shade = mix(1.0, grain.occlusion, 0.6 * lit.rich);
        }
        albedo = simple;
    }
    albedo *= mix(0.78, 1.0, smoothstep(0.0, 2.5, wall.at.y));
    let sky = sky_at(normal, lit.up);
    let open = 1.0 - lit.blocked;
    var light = (sky.ambient * (1.0 - lit.shut) * shade + sky.sunny * open) * cast_shadow(lit.shadow_at, lit.normal);
    var color = albedo * light;
    if lit.rich > 0.0 {
        let mirrored = reflect(lit.view, normal);
        let sheen = pow(max(dot(mirrored, sky.towards), 0.0), mix(64.0, 6.0, roughness)) * (1.0 - roughness);
        color += sky.sunny * open * sheen * 0.5 * lit.rich * cast_shadow(lit.shadow_at, lit.normal);
    }
    if surface.glass > 0.0 {
        let pane = glazed(surface, lit, light, sky);
        color = mix(color, pane, surface.glass);
    }
    return color;
}

fn glazed(surface: Surface, lit: Lit, light: vec3<f32>, sky: Sky) -> vec3<f32> {
    let cosine = clamp(-dot(lit.view, lit.normal), 0.0, 1.0);
    let fresnel = surface.reflectivity + (1.0 - surface.reflectivity) * pow(1.0 - cosine, 5.0);
    let mirrored = reflect(lit.view, lit.normal);
    let seen = reflected_sky(mirrored, lit.up, sky.day) * surface.glass_tint * (1.0 - 0.6 * lit.shut);
    let direct = max(dot(lit.normal, globals.sun_direction), 0.0);
    let glint = pow(max(dot(mirrored, globals.sun_direction), 0.0), 300.0) * step(0.001, direct) * globals.uses_real_sun * (1.0 - lit.blocked);
    let inside = surface.inside * light * 0.35 + surface.glow;
    return mix(inside, seen, fresnel) + vec3<f32>(3.0, 2.7, 2.2) * glint * fresnel;
}

fn painted_shadow(wall: Wall, surface: Surface, lit: Lit) -> f32 {
    if lit.rich <= 0.0 || surface.glass <= 0.02 {
        return 0.0;
    }
    let towards = sky_at(lit.normal, lit.up).towards;
    let sun = vec3<f32>(dot(towards, lit.along), dot(towards, lit.up), dot(towards, lit.normal));
    if sun.z <= 0.03 {
        return 0.0;
    }
    var shifted = wall;
    shifted.at += sun.xy / max(sun.z, 0.3) * 0.2;
    let beyond = facade(shifted);
    return surface.glass * (1.0 - beyond.glass) * lit.rich;
}

fn blinds(shade: vec3<f32>, point: vec2<f32>, size: vec2<f32>, key: u32, footprint: f32) -> vec3<f32> {
    let pick = chance(key, 40u);
    if pick > 0.38 {
        return shade;
    }
    let drop = 0.25 + 0.65 * chance(key, 41u);
    if point.y < size.y * (0.5 - drop) {
        return shade;
    }
    let slats = repeated(point.y, 0.0, 0.025, 0.09, footprint);
    var cloth = array<vec3<f32>, 4>(
        vec3<f32>(0.55, 0.52, 0.44), vec3<f32>(0.62, 0.63, 0.64),
        vec3<f32>(0.34, 0.24, 0.14), vec3<f32>(0.14, 0.2, 0.26),
    );
    return cloth[u32(chance(key, 42u) * 3.99)] * (1.0 - 0.35 * slats);
}

fn faded_near(position: vec3<f32>, reach: f32, clip: vec2<f32>) -> bool {
    if reach <= 0.0 {
        return false;
    }
    let weight = 1.0 - smoothstep(reach * 0.82, reach, length(position));
    let threshold = fract(52.9829189 * fract(dot(floor(clip), vec2<f32>(0.06711056, 0.00583715))));
    return threshold < weight;
}

fn richness(distance: f32) -> f32 {
    if facade_settings.level < 0.5 {
        return 0.0;
    }
    return 1.0 - smoothstep(facade_settings.relief_m * 0.7, facade_settings.relief_m, distance);
}
