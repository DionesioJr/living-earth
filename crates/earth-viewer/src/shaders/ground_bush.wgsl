struct Settings {
    mip_bias: f32,
    distance_scale: f32,
    density: f32,
}

@group(1) @binding(0) var leaf_color: texture_2d_array<f32>;
@group(1) @binding(1) var leaf_sampler: sampler;
@group(1) @binding(2) var<uniform> settings: Settings;

struct BushInput {
    @builtin(vertex_index) index: u32,
    @location(0) place: vec4<f32>,
    @location(1) ground: vec4<f32>,
    @location(2) form: vec2<f32>,
    @location(3) traits: vec4<f32>,
    @location(7) offset: vec3<f32>,
    @location(8) east: vec3<f32>,
    @location(9) north: vec3<f32>,
    @location(10) up: vec3<f32>,
}

struct BushOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) up: vec3<f32>,
    @location(2) card: vec2<f32>,
    @location(3) side: vec3<f32>,
    @location(4) @interpolate(flat) traits: vec4<f32>,
}

const SPRIG_LAYER: i32 = 14;
const END_M: f32 = 750.0;

@vertex
fn vertex_main(input: BushInput) -> BushOutput {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let corner = corners[input.index];
    let root = input.offset + input.east * input.place.x + input.north * input.place.y
        + input.up * (input.place.z + input.place.w * globals.exaggeration);
    let distance = length(root) / settings.distance_scale;
    let appear = smoothstep(95.0, 150.0, distance);
    let leaves = 1.0 - smoothstep(END_M * 0.65, END_M, distance);
    let rank = input.traits.y;
    let side = normalize(cross(input.up, root));
    let position = root + side * corner.x * input.form.x * 1.08
        + input.up * (corner.y * input.form.y - 0.06 + distance * 0.001);
    var output: BushOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    if rank > appear * leaves * min(settings.density, 1.0) * 1.02 || appear <= 0.0 {
        output.clip = vec4<f32>(0.0);
    }
    output.view_position = position;
    output.up = input.up;
    output.card = corner;
    output.side = side;
    output.traits = vec4<f32>(input.traits.x * 255.0, input.traits.z, input.ground.w, distance);
    return output;
}

fn leaf_tone(tone: u32) -> vec3<f32> {
    var table = array<vec3<f32>, 5>(
        vec3<f32>(0.072, 0.130, 0.028),
        vec3<f32>(0.105, 0.150, 0.085),
        vec3<f32>(0.036, 0.078, 0.022),
        vec3<f32>(0.125, 0.118, 0.042),
        vec3<f32>(0.090, 0.130, 0.030),
    );
    return table[min(tone, 4u)];
}

@fragment
fn fragment_main(input: BushOutput) -> @location(0) vec4<f32> {
    let uv = vec2<f32>(input.card.x * 0.5 + 0.5, 1.0 - input.card.y);
    let turned = uv + vec2<f32>(input.traits.y * 0.3, input.traits.y * 0.17);
    let leaves = textureSampleBias(leaf_color, leaf_sampler, turned * 1.7, SPRIG_LAYER, settings.mip_bias - 0.5);
    let dome = vec2<f32>(input.card.x, max(input.card.y - 0.35, 0.0) / 0.65);
    let ragged = length(dome) + (0.45 - leaves.a) * 0.35;
    if ragged > 0.98 {
        discard;
    }
    let up = normalize(input.up);
    let toward = -normalize(input.view_position);
    let bulge = sqrt(max(1.0 - dot(dome, dome), 0.0));
    let normal = normalize(input.side * dome.x + up * (dome.y + 0.35) + toward * bulge);
    let value = dot(leaves.rgb, vec3<f32>(0.3, 0.6, 0.1));
    let albedo = leaf_tone(u32(round(input.traits.x))) * (0.55 + 2.6 * value * leaves.a);
    let shade = mix(0.4, 1.0, input.card.y);
    let color = lit(input.view_position, normal, up, albedo, shade, 0.8, 0.8);
    return vec4<f32>(with_haze(color, length(input.view_position)), 1.0);
}

