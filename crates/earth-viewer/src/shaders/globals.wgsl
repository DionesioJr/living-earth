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
    sky_exposure: f32,
    sky_steps: f32,
}

@group(0) @binding(0) var<uniform> globals: Globals;

const INVERSE_RADII_SQUARED: vec3<f32> = vec3<f32>(1.0, 1.0, 1.006739497);

fn surface_up(tile_center: vec3<f32>, position: vec3<f32>) -> vec3<f32> {
    return normalize((tile_center + position) * INVERSE_RADII_SQUARED);
}

fn with_haze(color: vec3<f32>, distance: f32) -> vec3<f32> {
    let through = exp(-distance * globals.air_extinction);
    return mix(globals.haze_color, color, through);
}
