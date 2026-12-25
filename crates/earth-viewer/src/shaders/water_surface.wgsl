const RIVER_COLOR: vec3<f32> = vec3<f32>(0.035, 0.135, 0.175);
const SHALLOW_SEA_COLOR: vec3<f32> = vec3<f32>(0.06, 0.34, 0.38);
const SEABED_SAND: vec3<f32> = vec3<f32>(0.38, 0.31, 0.20);
const WET_SAND: vec3<f32> = vec3<f32>(0.25, 0.19, 0.12);
const WATER_ABSORPTION_PER_M: vec3<f32> = vec3<f32>(0.30, 0.075, 0.055);
const MOON_COLOR: vec3<f32> = vec3<f32>(0.55, 0.65, 0.85);

fn coast_mask(texel: vec2<f32>) -> f32 {
    let at = cell_fraction(texel);
    var sum = textureSampleLevel(water_texture, surface_sampler, at, 1.0).g;
    var most = sum;
    for (var index = 0u; index < 12u; index += 1u) {
        let angle = f32(index) * 0.5235988;
        let radius = select(7.0, 13.0, index % 2u == 0u) / 512.0;
        let around = at + vec2<f32>(cos(angle), sin(angle)) * radius;
        let sea = textureSampleLevel(water_texture, surface_sampler, around, 1.0).g;
        sum += sea;
        most = max(most, sea);
    }
    return sum / 13.0 / select(1.0, 0.5, most < 0.6);
}

const TIDAL_TOP_M: f32 = 4.0;
const TIDAL_BOTTOM_M: f32 = -12.0;

fn is_tidal_water(water: vec2<f32>, height: f32) -> bool {
    return globals.sea > 0.99 && water.x > 0.5
        && height > TIDAL_BOTTOM_M && height < TIDAL_TOP_M;
}
