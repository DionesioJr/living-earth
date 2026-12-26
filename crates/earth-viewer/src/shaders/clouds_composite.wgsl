struct Composite {
    near: f32,
    sea_level: f32,
    sea: f32,
    height: f32,
}

@group(0) @binding(1) var cloud_image: texture_2d<f32>;
@group(0) @binding(2) var scene_depth: texture_depth_multisampled_2d;
@group(0) @binding(3) var<uniform> composite: Composite;

const SEA_SHADE: f32 = 0.28;
const GLINT_SHADE: f32 = 0.75;

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn closeness(depth: f32) -> f32 {
    return log(composite.near / max(depth, 1.0e-12));
}

@fragment
fn fragment_main(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let size = textureDimensions(scene_depth);
    let full = min(vec2<u32>(pixel.xy), size - 1u);
    let depth = textureLoad(scene_depth, full, 0);
    let own = closeness(depth);
    let image = vec2<i32>(textureDimensions(cloud_image));
    let scale = vec2<f32>(image) / vec2<f32>(size);
    let position = (vec2<f32>(full) + 0.5) * scale - 0.5;
    let base = vec2<i32>(floor(position));
    let part = position - floor(position);
    var total = vec4<f32>(0.0);
    var weight_sum = 0.0;
    for (var row = 0; row <= 1; row += 1) {
        for (var column = 0; column <= 1; column += 1) {
            let texel = clamp(base + vec2<i32>(column, row), vec2<i32>(0), image - 1);
            let at = min(vec2<u32>((vec2<f32>(texel) + 0.5) / scale), size - 1u);
            let other = closeness(textureLoad(scene_depth, at, 0));
            let near = select(1.0 - part.x, part.x, column == 1) * select(1.0 - part.y, part.y, row == 1);
            let weight = (near + 0.02) * (exp(-abs(other - own) * 6.0) + 1.0e-4);
            total += textureLoad(cloud_image, texel, 0) * weight;
            weight_sum += weight;
        }
    }
    var color = total / weight_sum;
    if composite.sea > 0.0 {
        let uv = (vec2<f32>(full) + 0.5) / vec2<f32>(size);
        let screen = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
        let direction = normalize(
            globals.camera_forward
                + globals.camera_right * screen.x * globals.tan_half_width
                + globals.camera_up * screen.y * globals.tan_half_height,
        );
        let above = composite.height - composite.sea_level;
        let downward = -dot(direction, globals.local_up);
        let reach = downward * downward - above / 3185500.0;
        if above > 0.0 && downward > 0.0 && reach > 0.0 {
            let surface = 2.0 * above / (downward + sqrt(reach));
            let seen = composite.near / max(depth, 1.0e-12) / max(dot(direction, globals.camera_forward), 0.05);
            if seen > surface * 0.999 {
                let mirrored = reflect(direction, globals.local_up);
                let glint = smoothstep(0.88, 0.995, dot(mirrored, cloud_shade.sun.xyz));
                let shade = cloud_shadow(direction * surface) * mix(SEA_SHADE, GLINT_SHADE, glint);
                color.a = 1.0 - (1.0 - color.a) * (1.0 - shade);
            }
        }
    }
    return color;
}
