@group(0) @binding(0) var leaf_color: texture_2d_array<f32>;
@group(0) @binding(1) var bark_color: texture_2d_array<f32>;
@group(0) @binding(2) var leaf_sampler: sampler;
@group(0) @binding(3) var bark_sampler: sampler;

const HALF_TURN: f32 = 3.14159265;
const ASPECT: f32 = 2.2;
const BOUND: f32 = 1.4;
const VIEWS: u32 = 24u;
const VARIANTS: u32 = 5u;
const ELEVATIONS: vec3<f32> = vec3<f32>(0.09, 0.61, 1.31);

struct VertexInput {
    @builtin(instance_index) instance: u32,
    @location(0) place: vec4<f32>,
    @location(1) offset: vec4<f32>,
    @location(2) normal: vec4<f32>,
    @location(3) uv: vec2<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) shade: f32,
    @location(3) @interpolate(flat) kind: vec2<u32>,
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let view = input.instance % VIEWS;
    let species = input.instance / VIEWS / VARIANTS;
    let azimuth = f32(view % 8u) / 8.0 * 2.0 * HALF_TURN;
    let elevation = ELEVATIONS[view / 8u];
    let toward = vec3<f32>(cos(elevation) * cos(azimuth), cos(elevation) * sin(azimuth), sin(elevation));
    let side = normalize(cross(vec3<f32>(0.0, 0.0, 1.0), toward));
    let top = cross(toward, side);
    let local = input.place.xyz * vec3<f32>(1.0, 1.0, ASPECT) + input.offset.xyz
        - vec3<f32>(0.0, 0.0, ASPECT * 0.5);
    let half_height = ASPECT * 0.5 * cos(elevation) + BOUND * sin(elevation);
    var output: VertexOutput;
    output.clip = vec4<f32>(
        dot(local, side) / BOUND,
        dot(local, top) / half_height,
        0.5 + dot(local, toward) / 12.0,
        1.0,
    );
    output.normal = input.normal.xyz;
    output.uv = input.uv;
    output.shade = input.offset.w;
    output.kind = vec2<u32>(u32(input.place.w), species);
    return output;
}

struct Surface {
    @location(0) color: vec4<f32>,
    @location(1) normal: vec4<f32>,
}

@fragment
fn fragment_main(input: VertexOutput) -> Surface {
    let species = input.kind.y;
    var layer = 0;
    if species > 4u {
        layer = 3;
    } else if species > 3u {
        layer = 2;
    } else if species > 1u {
        layer = 1;
    }
    let leaf = textureSample(leaf_color, leaf_sampler, input.uv, i32(species));
    let bark = textureSample(bark_color, bark_sampler, input.uv, layer).rgb;
    var albedo = leaf.rgb;
    if input.kind.x == 0u {
        albedo = bark * select(1.1, 0.85, species < 2u);
        if species == 4u {
            albedo = bark * 1.9;
        }
        if species == 5u {
            albedo = palm_bark(bark, input.uv, 4.0);
        }
    } else if leaf.a < 0.5 {
        discard;
    } else if input.kind.x == 3u {
        albedo = vec3<f32>(0.78, 0.07, 0.008) * (dot(leaf.rgb, vec3<f32>(0.3, 0.6, 0.1)) * 3.0 + 0.45);
    }
    var output: Surface;
    output.color = vec4<f32>(albedo, 1.0);
    output.normal = vec4<f32>(normalize(input.normal) * 0.5 + 0.5, input.shade);
    return output;
}

struct Filtered {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex_blit(@builtin(vertex_index) index: u32) -> Filtered {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var output: Filtered;
    output.clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    output.uv = uv;
    return output;
}

@group(0) @binding(4) var source: texture_2d<f32>;

@fragment
fn fragment_blit(input: Filtered) -> @location(0) vec4<f32> {
    return textureSample(source, leaf_sampler, input.uv);
}
