@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;

const RCAS_LIMIT: f32 = 0.25 - 1.0 / 16.0;
const RCAS_SHARPNESS_STOPS: f32 = 0.2;
const SMALLEST: f32 = 1.0e-5;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return VertexOutput(vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0), uv);
}

fn approximate_reciprocal(value: f32) -> f32 {
    return bitcast<f32>(0x7ef07ebbu - bitcast<u32>(value));
}

fn approximate_inverse_root(value: f32) -> f32 {
    return bitcast<f32>(0x5f347d74u - (bitcast<u32>(value) >> 1u));
}

struct Edge {
    direction: vec2<f32>,
    length: f32,
}

fn add_edge(edge: ptr<function, Edge>, weight: f32, a: f32, b: f32, c: f32, d: f32, e: f32) {
    let across = d - b;
    let down = e - a;
    (*edge).direction += vec2<f32>(across, down) * weight;
    var horizontal = clamp(abs(across) * approximate_reciprocal(max(abs(d - c), abs(c - b))), 0.0, 1.0);
    var vertical = clamp(abs(down) * approximate_reciprocal(max(abs(e - c), abs(c - a))), 0.0, 1.0);
    horizontal *= horizontal;
    vertical *= vertical;
    (*edge).length += (horizontal + vertical) * weight;
}

struct Kernel {
    direction: vec2<f32>,
    stretch: vec2<f32>,
    lobe: f32,
    clip: f32,
}

struct Sum {
    color: vec3<f32>,
    weight: f32,
}

fn tap(sum: ptr<function, Sum>, kernel: Kernel, offset: vec2<f32>, color: vec3<f32>) {
    let direction = kernel.direction;
    let turned = vec2<f32>(
        dot(offset, direction),
        dot(offset, vec2<f32>(-direction.y, direction.x)),
    ) * kernel.stretch;
    let distance = min(dot(turned, turned), kernel.clip);
    var base = 2.0 / 5.0 * distance - 1.0;
    var window = kernel.lobe * distance - 1.0;
    base *= base;
    window *= window;
    let weight = (25.0 / 16.0 * base - (25.0 / 16.0 - 1.0)) * window;
    (*sum).color += color * weight;
    (*sum).weight += weight;
}

struct Quad {
    red: vec4<f32>,
    green: vec4<f32>,
    blue: vec4<f32>,
    luma: vec4<f32>,
}

fn gather(corner: vec2<f32>) -> Quad {
    let at = corner / vec2<f32>(textureDimensions(source));
    let red = textureGather(0, source, source_sampler, at);
    let green = textureGather(1, source, source_sampler, at);
    let blue = textureGather(2, source, source_sampler, at);
    return Quad(red, green, blue, blue * 0.5 + (red * 0.5 + green));
}

@fragment
fn easu_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let position = input.uv * vec2<f32>(textureDimensions(source)) - 0.5;
    let base = floor(position);
    let part = position - base;

    let bc = gather(base + vec2<f32>(1.0, -1.0));
    let ijfe = gather(base + vec2<f32>(0.0, 1.0));
    let klhg = gather(base + vec2<f32>(2.0, 1.0));
    let on = gather(base + vec2<f32>(1.0, 3.0));

    let b_luma = bc.luma.x;
    let c_luma = bc.luma.y;
    let i_luma = ijfe.luma.x;
    let j_luma = ijfe.luma.y;
    let f_luma = ijfe.luma.z;
    let e_luma = ijfe.luma.w;
    let k_luma = klhg.luma.x;
    let l_luma = klhg.luma.y;
    let h_luma = klhg.luma.z;
    let g_luma = klhg.luma.w;
    let o_luma = on.luma.z;
    let n_luma = on.luma.w;

    var edge = Edge(vec2<f32>(0.0), 0.0);
    add_edge(&edge, (1.0 - part.x) * (1.0 - part.y), b_luma, e_luma, f_luma, g_luma, j_luma);
    add_edge(&edge, part.x * (1.0 - part.y), c_luma, f_luma, g_luma, h_luma, k_luma);
    add_edge(&edge, (1.0 - part.x) * part.y, f_luma, i_luma, j_luma, k_luma, n_luma);
    add_edge(&edge, part.x * part.y, g_luma, j_luma, k_luma, l_luma, o_luma);

    var direction = edge.direction;
    let squared = dot(direction, direction);
    if squared < 1.0 / 32768.0 {
        direction = vec2<f32>(1.0, 0.0);
    } else {
        direction *= approximate_inverse_root(squared);
    }
    var length = edge.length * 0.5;
    length *= length;
    let stretch = dot(direction, direction) * approximate_reciprocal(max(abs(direction.x), abs(direction.y)));
    let lobe = 0.5 + (1.0 / 4.0 - 0.04 - 0.5) * length;
    let kernel = Kernel(
        direction,
        vec2<f32>(1.0 + (stretch - 1.0) * length, 1.0 - 0.5 * length),
        lobe,
        approximate_reciprocal(lobe),
    );

    let b = vec3<f32>(bc.red.x, bc.green.x, bc.blue.x);
    let c = vec3<f32>(bc.red.y, bc.green.y, bc.blue.y);
    let i = vec3<f32>(ijfe.red.x, ijfe.green.x, ijfe.blue.x);
    let j = vec3<f32>(ijfe.red.y, ijfe.green.y, ijfe.blue.y);
    let f = vec3<f32>(ijfe.red.z, ijfe.green.z, ijfe.blue.z);
    let e = vec3<f32>(ijfe.red.w, ijfe.green.w, ijfe.blue.w);
    let k = vec3<f32>(klhg.red.x, klhg.green.x, klhg.blue.x);
    let l = vec3<f32>(klhg.red.y, klhg.green.y, klhg.blue.y);
    let h = vec3<f32>(klhg.red.z, klhg.green.z, klhg.blue.z);
    let g = vec3<f32>(klhg.red.w, klhg.green.w, klhg.blue.w);
    let o = vec3<f32>(on.red.z, on.green.z, on.blue.z);
    let n = vec3<f32>(on.red.w, on.green.w, on.blue.w);

    var sum = Sum(vec3<f32>(0.0), 0.0);
    tap(&sum, kernel, vec2<f32>(0.0, -1.0) - part, b);
    tap(&sum, kernel, vec2<f32>(1.0, -1.0) - part, c);
    tap(&sum, kernel, vec2<f32>(-1.0, 1.0) - part, i);
    tap(&sum, kernel, vec2<f32>(0.0, 1.0) - part, j);
    tap(&sum, kernel, vec2<f32>(0.0, 0.0) - part, f);
    tap(&sum, kernel, vec2<f32>(-1.0, 0.0) - part, e);
    tap(&sum, kernel, vec2<f32>(1.0, 1.0) - part, k);
    tap(&sum, kernel, vec2<f32>(2.0, 1.0) - part, l);
    tap(&sum, kernel, vec2<f32>(2.0, 0.0) - part, h);
    tap(&sum, kernel, vec2<f32>(1.0, 0.0) - part, g);
    tap(&sum, kernel, vec2<f32>(1.0, 2.0) - part, o);
    tap(&sum, kernel, vec2<f32>(0.0, 2.0) - part, n);

    let lowest = min(min(f, g), min(j, k));
    let highest = max(max(f, g), max(j, k));
    return vec4<f32>(clamp(sum.color / sum.weight, lowest, highest), 1.0);
}

fn load(at: vec2<i32>) -> vec3<f32> {
    let last = vec2<i32>(textureDimensions(source)) - 1;
    return textureLoad(source, clamp(at, vec2<i32>(0), last), 0).rgb;
}

fn linear_from_srgb(color: vec3<f32>) -> vec3<f32> {
    let low = color / 12.92;
    let high = pow((color + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, color <= vec3<f32>(0.04045));
}

@fragment
fn rcas_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let at = vec2<i32>(input.clip.xy);
    let b = load(at + vec2<i32>(0, -1));
    let d = load(at + vec2<i32>(-1, 0));
    let e = load(at);
    let f = load(at + vec2<i32>(1, 0));
    let h = load(at + vec2<i32>(0, 1));
    let lowest = min(min(b, d), min(f, h));
    let highest = max(max(b, d), max(f, h));
    let hit_lowest = min(lowest, e) / max(4.0 * highest, vec3<f32>(SMALLEST));
    let hit_highest = (1.0 - max(highest, e)) / min(4.0 * lowest - 4.0, vec3<f32>(-SMALLEST));
    let channels = max(-hit_lowest, hit_highest);
    let strongest = max(channels.r, max(channels.g, channels.b));
    let lobe = max(-RCAS_LIMIT, min(strongest, 0.0)) * exp2(-RCAS_SHARPNESS_STOPS);
    let color = (lobe * (b + d + h + f) + e) / (4.0 * lobe + 1.0);
    return vec4<f32>(linear_from_srgb(color), 1.0);
}
