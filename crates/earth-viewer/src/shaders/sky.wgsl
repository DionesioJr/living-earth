struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) screen: vec2<f32>,
}

const FARTHEST_DEPTH: f32 = 1.0e-30;
const SPACE_COLOR: vec3<f32> = vec3<f32>(0.0015, 0.002, 0.004);
const EARTH_RADIUS_IN_MOON_DISTANCES: f32 = 0.0166;

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    let screen = vec2<f32>(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0);
    var output: VertexOutput;
    output.clip = vec4<f32>(screen, FARTHEST_DEPTH, 1.0);
    output.screen = screen;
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

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let ray = normalize(
        globals.camera_forward
            + globals.camera_right * input.screen.x * globals.tan_half_width
            + globals.camera_up * input.screen.y * globals.tan_half_height,
    );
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
        if globals.daylight < 1.0 {
            color += moon_halo(ray);
        }
    }
    color += (0.0003 + 0.006 * color) * screen_noise(input.clip.xy);
    return vec4<f32>(mix(SPACE_COLOR, color, globals.sky), 1.0);
}
