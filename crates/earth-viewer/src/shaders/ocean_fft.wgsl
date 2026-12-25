const SIZE: u32 = 128u;
const HALF: u32 = 64u;
const TAU: f32 = 6.2831853;
const GRAVITY: f32 = 9.80665;
const LOOP_FREQUENCY: f32 = 0.0062831853;
const CHOPPINESS: f32 = 1.0;
const FOAM_RECOVERY_PER_S: f32 = 0.5;

struct Simulation {
    lengths: vec4<f32>,
    time: f32,
    elapsed: f32,
}

@group(0) @binding(0) var<uniform> simulation: Simulation;
@group(0) @binding(1) var<storage, read> initial: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> field: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> folding: array<f32>;
@group(0) @binding(4) var maps: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(5) var finer: texture_2d_array<f32>;

var<workgroup> butterflies: array<array<vec4<f32>, 128>, 4>;

fn cell_of(column: u32, row: u32, cascade: u32) -> u32 {
    return (cascade * SIZE + row) * SIZE + column;
}

fn product(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
}

fn packed(first: vec2<f32>, second: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(first.x - second.y, first.y + second.x);
}

@compute @workgroup_size(8, 8)
fn evolve(@builtin(global_invocation_id) id: vec3<u32>) {
    let cell = cell_of(id.x, id.y, id.z);
    let k = (vec2<f32>(id.xy) - f32(HALF)) * (TAU / simulation.lengths[id.z]);
    let number = max(length(k), 0.000001);
    let frequency = floor(sqrt(GRAVITY * number) / LOOP_FREQUENCY) * LOOP_FREQUENCY;
    let turn = vec2<f32>(cos(frequency * simulation.time), sin(frequency * simulation.time));
    let start = initial[cell];
    let height = product(start.xy, vec2<f32>(turn.x, -turn.y)) + product(start.zw, turn);
    let turned = vec2<f32>(-height.y, height.x);
    let slopes = packed(turned * k.x, turned * k.y);
    let stretch = packed(-height * k.x * k.x / number, -height * k.y * k.y / number);
    field[2u * cell] = vec4<f32>(slopes, stretch);
    field[2u * cell + 1u] = vec4<f32>(-height * k.x * k.y / number, 0.0, 0.0);
}

fn transform(element: u32) -> u32 {
    var source = 0u;
    for (var span = 1u; span < SIZE; span *= 2u) {
        workgroupBarrier();
        let within = element % (2u * span);
        let k = within % span;
        let origin = element / (2u * span) * span + k;
        let angle = TAU * f32(k) / f32(2u * span);
        let twiddle = vec2<f32>(cos(angle), sin(angle)) * select(1.0, -1.0, within >= span);
        for (var part = 0u; part < 2u; part += 1u) {
            let a = butterflies[2u * source + part][origin];
            let b = butterflies[2u * source + part][origin + HALF];
            butterflies[2u * (1u - source) + part][element] =
                a + vec4<f32>(product(b.xy, twiddle), product(b.zw, twiddle));
        }
        source = 1u - source;
    }
    return source;
}

fn transform_line(element: u32, first: u32, stride: u32) {
    let cell = first + element * stride;
    butterflies[0][element] = field[2u * cell];
    butterflies[1][element] = field[2u * cell + 1u];
    let result = transform(element);
    field[2u * cell] = butterflies[2u * result][element];
    field[2u * cell + 1u] = butterflies[2u * result + 1u][element];
}

@compute @workgroup_size(128)
fn rows(@builtin(local_invocation_id) local: vec3<u32>, @builtin(workgroup_id) group: vec3<u32>) {
    transform_line(local.x, cell_of(0u, group.x, group.y), 1u);
}

@compute @workgroup_size(128)
fn columns(@builtin(local_invocation_id) local: vec3<u32>, @builtin(workgroup_id) group: vec3<u32>) {
    transform_line(local.x, cell_of(group.x, 0u, group.y), SIZE);
}

@compute @workgroup_size(8, 8)
fn assemble(@builtin(global_invocation_id) id: vec3<u32>) {
    let cell = cell_of(id.x, id.y, id.z);
    let sign = 1.0 - 2.0 * f32((id.x + id.y) % 2u);
    let first = field[2u * cell] * sign;
    let cross = field[2u * cell + 1u].x * sign * CHOPPINESS;
    let stretch = 1.0 + CHOPPINESS * first.zw;
    let jacobian = stretch.x * stretch.y - cross * cross;
    let recovered = folding[cell] + simulation.elapsed * FOAM_RECOVERY_PER_S / max(jacobian, 0.5);
    folding[cell] = min(jacobian, recovered);
    let slope = first.xy / max(stretch, vec2<f32>(0.3));
    textureStore(maps, id.xy, id.z, vec4<f32>(slope, dot(slope, slope), folding[cell]));
}

@compute @workgroup_size(8, 8)
fn downsample(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(maps)) {
        return;
    }
    let corner = id.xy * 2u;
    var sum = vec4<f32>(0.0);
    for (var index = 0u; index < 4u; index += 1u) {
        sum += textureLoad(finer, corner + vec2<u32>(index % 2u, index / 2u), id.z, 0);
    }
    textureStore(maps, id.xy, id.z, sum * 0.25);
}
