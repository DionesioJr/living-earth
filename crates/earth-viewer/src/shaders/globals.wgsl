struct Lamps {
    east: vec4<f32>,
    north: vec4<f32>,
    origin: vec4<f32>,
    cells: array<vec4<u32>, 128>,
    posts: array<vec4<f32>, 128>,
    tints: array<vec4<f32>, 128>,
}

struct Globals {
    view_projection: mat4x4<f32>,
    sun_direction: vec3<f32>,
    uses_real_sun: f32,
    relief_light: vec3<f32>,
    daylight: f32,
    camera_up: vec3<f32>,
    tan_half_height: f32,
    camera_right: vec3<f32>,
    tan_half_width: f32,
    camera_forward: vec3<f32>,
    sky: f32,
    local_up: vec3<f32>,
    sea: f32,
    haze_color: vec3<f32>,
    haze_density: f32,
    exaggeration: f32,
    pixels_per_radian: f32,
    sea_level: f32,
    wave_amplitude: f32,
    moon_direction: vec3<f32>,
    moon_light: f32,
    waves: array<vec4<f32>, 8>,
    snow_amount: f32,
    sea_ice_amount: f32,
    air_extinction: vec3<f32>,
    physical_sky: f32,
    planet_eye: vec3<f32>,
    view_radius: f32,
    sky_sun: vec3<f32>,
    moon_strength: f32,
    space_weight: f32,
    exposure: f32,
    sky_steps: f32,
    spare_air: f32,
    lamp_unit: f32,
    overcast: f32,
    eye_height: f32,
    clear_air: f32,
    moon_beam_top: vec3<f32>,
    spare_moon: f32,
    sky_rows: array<vec4<f32>, 96>,
    lamps: Lamps,
}

@group(0) @binding(0) var<uniform> globals: Globals;

const INVERSE_RADII_SQUARED: vec3<f32> = vec3<f32>(1.0, 1.0, 1.006739497);

fn surface_up(tile_center: vec3<f32>, position: vec3<f32>) -> vec3<f32> {
    return normalize((tile_center + position) * INVERSE_RADII_SQUARED);
}

const SKY_ROWS: u32 = 24u;
const LOWEST_SINE: f32 = -0.3;
const ARTIFICIAL_SINE: f32 = 0.8;
const PER_PI: f32 = 0.31830989;
const NIGHT_GLOW: vec3<f32> = vec3<f32>(0.00034, 0.00036, 0.00042);
const OVERCAST_SKY: f32 = 0.6;
const OVERCAST_DIFFUSE: f32 = 0.3;
const CLOUD_SHADE_KEPT: f32 = 0.3;
const CLOUD_SHADE_TINT: vec3<f32> = vec3<f32>(0.97, 1.0, 1.05);
const LAMP_CELL_M: f32 = 16.0;
const LAMP_CELLS_ACROSS: i32 = 16;
const LAMP_EDGE_M: f32 = 24.0;
const NO_LAMP: u32 = 255u;

var<private> cloud_over: f32;
var<private> lit_place: vec4<f32>;

struct SkyRow {
    sun: vec3<f32>,
    flat_light: vec3<f32>,
    upward: vec3<f32>,
    sunward: vec3<f32>,
}

fn warped_sine(sine: f32) -> f32 {
    return sign(sine) * sqrt(abs(sine));
}

fn sky_row(sine: f32) -> SkyRow {
    let low = warped_sine(LOWEST_SINE);
    let place = (warped_sine(clamp(sine, LOWEST_SINE, 1.0)) - low) / (1.0 - low) * f32(SKY_ROWS - 1u);
    let index = min(u32(place), SKY_ROWS - 2u);
    let part = place - f32(index);
    let first = index * 4u;
    let next = first + 4u;
    return SkyRow(
        mix(globals.sky_rows[first].rgb, globals.sky_rows[next].rgb, part),
        mix(globals.sky_rows[first + 1u].rgb, globals.sky_rows[next + 1u].rgb, part),
        mix(globals.sky_rows[first + 2u].rgb, globals.sky_rows[next + 2u].rgb, part),
        mix(globals.sky_rows[first + 3u].rgb, globals.sky_rows[next + 3u].rgb, part),
    );
}

fn light_direction() -> vec3<f32> {
    if globals.uses_real_sun < 0.5 {
        return globals.relief_light;
    }
    return globals.sun_direction;
}

fn sun_sine(up: vec3<f32>) -> f32 {
    if globals.uses_real_sun < 0.5 {
        return ARTIFICIAL_SINE;
    }
    return dot(up, globals.sun_direction);
}

fn sun_beam(up: vec3<f32>) -> vec3<f32> {
    return sky_row(sun_sine(up)).sun;
}

fn moon_beam(up: vec3<f32>) -> vec3<f32> {
    if globals.uses_real_sun < 0.5 {
        return vec3<f32>(0.0);
    }
    return globals.moon_beam_top * sky_row(dot(up, globals.moon_direction)).sun;
}

fn dome_light(row: SkyRow, normal: vec3<f32>, up: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    let level = light - up * dot(up, light);
    let toward = level / max(length(level), 1.0e-4);
    return max(row.flat_light + row.upward * dot(normal, up) + row.sunward * dot(normal, toward), vec3<f32>(0.0));
}

fn open_sky_light(normal: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
    let row = sky_row(sun_sine(up));
    var light = dome_light(row, normal, up, light_direction());
    if globals.uses_real_sun < 0.5 {
        return light;
    }
    if globals.overcast > 0.0 {
        let through = row.sun * max(sun_sine(up), 0.0) * OVERCAST_DIFFUSE + (row.flat_light + row.upward) * OVERCAST_SKY;
        let grey = dot(through, vec3<f32>(0.2126, 0.7152, 0.0722)) * (0.65 + 0.35 * dot(normal, up));
        light = mix(light, vec3<f32>(grey), globals.overcast);
    }
    let moon_up = sky_row(dot(up, globals.moon_direction));
    light += globals.moon_beam_top * dome_light(moon_up, normal, up, globals.moon_direction);
    return light + NIGHT_GLOW * (0.75 + 0.25 * dot(normal, up));
}

fn cloud_fill(normal: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
    let sine = sun_sine(up);
    let row = sky_row(sine);
    let full = row.sun * max(sine, 0.0) + row.flat_light + row.upward;
    let grey = dot(full, vec3<f32>(0.2126, 0.7152, 0.0722)) * CLOUD_SHADE_KEPT;
    return CLOUD_SHADE_TINT * (grey * (0.7 + 0.3 * dot(normal, up)));
}

fn lamp_grid(position: vec3<f32>) -> vec2<f32> {
    let level = vec2<f32>(dot(position, globals.lamps.east.xyz), dot(position, globals.lamps.north.xyz));
    return (level - globals.lamps.origin.xy) / LAMP_CELL_M;
}

fn lamp_cover(position: vec3<f32>) -> f32 {
    if globals.lamps.east.w <= 0.0 {
        return 0.0;
    }
    let grid = lamp_grid(position);
    let inside = min(grid, vec2<f32>(f32(LAMP_CELLS_ACROSS)) - grid) * LAMP_CELL_M;
    return clamp(min(inside.x, inside.y) / LAMP_EDGE_M, 0.0, 1.0);
}

fn lamp_light(normal: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
    if lit_place.w <= 0.0 {
        return vec3<f32>(0.0);
    }
    let strength = lamp_cover(lit_place.xyz) * lamps_on(up);
    if strength <= 0.0 {
        return vec3<f32>(0.0);
    }
    let cell = vec2<i32>(clamp(floor(lamp_grid(lit_place.xyz)), vec2<f32>(0.0), vec2<f32>(f32(LAMP_CELLS_ACROSS - 1))));
    let index = u32(cell.y * LAMP_CELLS_ACROSS + cell.x);
    var total = vec3<f32>(0.0);
    for (var slot = 0u; slot < 8u; slot++) {
        let word = globals.lamps.cells[index / 2u][(index % 2u) * 2u + slot / 4u];
        let found = (word >> ((slot % 4u) * 8u)) & NO_LAMP;
        if found == NO_LAMP {
            break;
        }
        let post = globals.lamps.posts[found];
        let toward = post.xyz - lit_place.xyz;
        let apart = dot(toward, toward);
        let part = apart / (post.w * post.w);
        if part >= 1.0 {
            continue;
        }
        let fade = 1.0 - part * part;
        let facing = clamp((dot(normal, toward) * inverseSqrt(max(apart, 0.01)) + 0.2) / 1.2, 0.0, 1.0);
        total += globals.lamps.tints[found].rgb * (facing * fade * fade / (apart + 4.0));
    }
    return total * (strength * globals.lamp_unit / PER_PI);
}

fn sky_light(normal: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
    var light = open_sky_light(normal, up);
    let shade = cloud_over * smoothstep(0.0, 0.12, sun_sine(up)) * globals.uses_real_sun;
    if shade > 0.0 {
        light = mix(light, cloud_fill(normal, up), shade);
    }
    return light + lamp_light(normal, up);
}

fn sun_light(normal: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
    var light = sun_beam(up) * max(dot(normal, light_direction()), 0.0);
    if globals.uses_real_sun > 0.5 {
        light += moon_beam(up) * max(dot(normal, globals.moon_direction), 0.0);
    }
    return light;
}

fn surface_light(normal: vec3<f32>, up: vec3<f32>, visible: f32) -> vec3<f32> {
    return (sun_light(normal, up) * visible + sky_light(normal, up)) * PER_PI;
}

fn lamps_on(up: vec3<f32>) -> f32 {
    if globals.uses_real_sun < 0.5 {
        return 0.0;
    }
    return 1.0 - smoothstep(-0.04, 0.12, dot(up, globals.sun_direction));
}

fn glow(amount: vec3<f32>) -> vec3<f32> {
    return amount * globals.lamp_unit;
}

fn tone(radiance: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(1.0) - exp(-radiance * globals.exposure);
}

fn inverse_tone(color: vec3<f32>) -> vec3<f32> {
    return -log(vec3<f32>(1.0) - clamp(color, vec3<f32>(0.0), vec3<f32>(0.995))) / globals.exposure;
}
