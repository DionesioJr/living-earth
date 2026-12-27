struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) ground: f32,
    @location(2) normal: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) uv: vec2<f32>,
    @location(5) tile_offset: vec3<f32>,
    @location(6) tile_east: vec3<f32>,
    @location(7) tile_north: vec3<f32>,
    @location(8) tile_up: vec3<f32>,
    @location(9) place: vec4<f32>,
    @location(10) turn: vec4<f32>,
}

const SHOP_GLASS_MATERIAL: u32 = 30u;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) view_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) @interpolate(flat) up: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) @interpolate(flat) albedo: vec3<f32>,
    @location(5) @interpolate(flat) material: u32,
    @location(6) from_centre: f32,
}

const CONCRETE: u32 = 1u;
const SLABS: u32 = 2u;
const COBBLES: u32 = 3u;
const PAVERS: u32 = 4u;
const LAMP_GLASS: u32 = 5u;
const MASONRY: u32 = 6u;
const GRAIN: u32 = 7u;
const GRASS: u32 = 8u;
const RIPPLES: u32 = 9u;
const PLANKS: u32 = 10u;
const PORTUGUESE_STONE: u32 = 11u;
const MOSAIC: u32 = 12u;
const TILED: u32 = 13u;
const WORN: u32 = 14u;
const BRONZE: u32 = 15u;
const SCROLLS: u32 = 16u;
const SURFACE_BIAS_PIXELS: f32 = 2.0;

fn turned(local: vec2<f32>, turn: vec4<f32>) -> vec2<f32> {
    return vec2<f32>(turn.y, -turn.x) * local.x + vec2<f32>(turn.x, turn.y) * local.y;
}

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    let up = normalize(input.tile_up);
    let flat_position = input.place.xy + turned(input.position.xy * input.turn.zw, input.turn);
    let height = (input.place.w + input.ground) * globals.exaggeration + input.place.z + input.position.z;
    let position = input.tile_offset
        + input.tile_east * flat_position.x + input.tile_north * flat_position.y + up * height;
    let normal = turned(input.normal.xy, input.turn);
    var output: VertexOutput;
    output.clip = globals.view_projection * vec4<f32>(position, 1.0);
    output.clip.z *= 1.0 + SURFACE_BIAS_PIXELS / globals.pixels_per_radian;
    output.view_position = position;
    output.normal = input.tile_east * normal.x + input.tile_north * normal.y + up * input.normal.z;
    output.up = up;
    output.uv = input.uv;
    if u32(round(input.color.a * 255.0)) == SHOP_GLASS_MATERIAL {
        output.uv = vec2<f32>(input.uv.x, input.position.z);
    }
    output.albedo = input.color.rgb * input.color.rgb;
    output.material = u32(round(input.color.a * 255.0));
    output.from_centre = length(input.position.xy);
    return output;
}
