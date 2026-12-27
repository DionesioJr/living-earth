const PINK_GRANITE: u32 = 17u;
const SQUARE_BORDER: u32 = 18u;
const AZULEJO: u32 = 19u;
const DIAGONAL_GREY: u32 = 20u;
const GROOVED: u32 = 21u;
const ROSY_SETTS: u32 = 22u;
const HERRINGBONE: u32 = 23u;
const ROAD_CONCRETE: u32 = 24u;
const ROCK: u32 = 25u;
const FAN_SETTS: u32 = 26u;
const ARC_MOSAIC: u32 = 27u;
const WET_CONCRETE: u32 = 28u;

fn pixel_size(uv: vec2<f32>) -> f32 {
    return max(length(fwidth(uv)), 0.0005);
}

fn seam(edge: f32, width: f32, pixel: f32) -> f32 {
    return (1.0 - smoothstep(width - pixel, width + pixel, edge)) * min(width / pixel * 1.6, 1.0);
}

fn granite_grain(uv: vec2<f32>) -> f32 {
    let near = 1.0 - smoothstep(0.004, 0.018, pixel_size(uv));
    return 1.0 + (speckle(floor(uv / 0.007)) - 0.5) * 0.3 * near + (noise(uv / 0.09) - 0.5) * 0.1;
}

fn pieces(uv: vec2<f32>, size: vec2<f32>, bond: f32) -> vec4<f32> {
    let row = floor(uv.y / size.y);
    let shifted = vec2<f32>(uv.x + fract(row * bond) * size.x, uv.y);
    let cell = floor(shifted / size);
    let inside = shifted - cell * size;
    let edge = min(min(inside.x, size.x - inside.x), min(inside.y, size.y - inside.y));
    let shown = 1.0 - smoothstep(0.3, 0.9, pixel_size(uv) / size.y);
    return vec4<f32>(speckle(cell), speckle(cell + vec2<f32>(31.0, 7.0)), edge, shown);
}

fn pink_granite(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let piece = pieces(uv, vec2<f32>(0.40, 0.20), 0.5);
    let tone = mix(0.5, piece.x, piece.w);
    let hue = mix(0.5, piece.y, piece.w);
    var color = albedo * (0.93 + 0.14 * tone);
    color = mix(color, color * vec3<f32>(0.93, 1.02, 1.08), smoothstep(0.55, 0.9, hue));
    color = mix(color, color * vec3<f32>(1.06, 0.96, 0.91), smoothstep(0.45, 0.1, hue));
    let group = speckle(floor(uv / vec2<f32>(0.8, 0.6)) + vec2<f32>(9.0, 2.0));
    let far = 1.0 - smoothstep(0.12, 0.45, pixel_size(uv));
    color *= granite_grain(uv) * (1.0 + (noise(uv / 2.7) - 0.5) * 0.16 + (group - 0.5) * 0.13 * far);
    color *= 1.0 - 0.34 * seam(piece.z, 0.003, pixel_size(uv));
    let slab = floor(uv / vec2<f32>(0.4, 0.2));
    let mended = step(0.988, speckle(slab + vec2<f32>(41.0, 17.0))) * far;
    color = mix(color, color * vec3<f32>(0.74, 0.76, 0.8), mended);
    let soil = smoothstep(0.55, 0.9, noise(uv / 1.3 + vec2<f32>(23.0, 4.0)) * noise(uv / 0.37) * 2.0);
    color *= 1.0 - 0.2 * soil;
    let gum = step(0.992, speckle(floor(uv / 0.045))) * (1.0 - smoothstep(0.01, 0.04, pixel_size(uv)));
    color *= 1.0 - 0.45 * gum;
    let divider = abs(fract(uv.x / 4.4) - 0.5) * 4.4;
    return color * (1.0 - 0.22 * seam(divider, 0.035, pixel_size(uv)));
}

fn worn_letters(along: f32, across: f32) -> f32 {
    let size = vec2<f32>(0.26, 0.40);
    let cell = floor(along / size.x);
    let at = vec2<f32>(along / size.x - cell, across / size.y);
    if at.x < 0.12 || at.x > 0.82 || at.y < 0.0 || at.y > 1.0 || speckle(vec2<f32>(cell, 3.0)) < 0.16 {
        return 0.0;
    }
    let inner = vec2<f32>((at.x - 0.12) / 0.7, at.y);
    let thick = 0.11;
    var ink = 0.0;
    if speckle(vec2<f32>(cell, 11.0)) < 0.75 {
        ink = max(ink, step(inner.x, thick * 1.6));
    }
    if speckle(vec2<f32>(cell, 13.0)) < 0.5 {
        ink = max(ink, step(1.0 - thick * 1.6, inner.x));
    }
    if speckle(vec2<f32>(cell, 17.0)) < 0.6 {
        ink = max(ink, step(inner.y, thick));
    }
    if speckle(vec2<f32>(cell, 19.0)) < 0.5 {
        ink = max(ink, step(abs(inner.y - 0.5), thick * 0.5));
    }
    if speckle(vec2<f32>(cell, 23.0)) < 0.55 {
        ink = max(ink, step(1.0 - thick, inner.y));
    }
    if speckle(vec2<f32>(cell, 29.0)) < 0.3 {
        ink = max(ink, step(abs(inner.x - inner.y), thick));
    }
    return ink * (0.45 + 0.55 * noise(vec2<f32>(along, across) / 0.05));
}

fn square_border(uv: vec2<f32>) -> vec3<f32> {
    let pixel = pixel_size(uv);
    let piece = pieces(uv, vec2<f32>(0.6, 0.4), 0.5);
    var color = vec3<f32>(0.27, 0.265, 0.255) * (1.0 + (piece.x - 0.5) * 0.16 * piece.w) * granite_grain(uv);
    color *= 1.0 - 0.3 * seam(piece.z, 0.003, pixel);
    let pink = seam(abs(uv.y - 1.2), 0.09, pixel);
    color = mix(color, vec3<f32>(0.42, 0.21, 0.19) * granite_grain(uv), pink);
    let letters = worn_letters(uv.x, uv.y - 0.56) * (1.0 - smoothstep(0.02, 0.09, pixel));
    color = mix(color, vec3<f32>(0.04, 0.038, 0.036), letters);
    let yellow = seam(uv.y, 0.16, pixel);
    let chipped = 0.6 + 0.4 * smoothstep(0.25, 0.55, noise(uv / 0.13));
    return mix(color, vec3<f32>(0.55, 0.36, 0.035), yellow * chipped);
}

fn azulejo(uv: vec2<f32>) -> vec3<f32> {
    let pixel = pixel_size(uv);
    let size = 0.2;
    let local = fract(uv / size) - 0.5;
    let folded = abs(local);
    let corner = abs(length(folded - 0.5) - 0.3) - 0.055;
    let diamond = folded.x + folded.y - 0.19;
    let ring = abs(length(local) - 0.27) - 0.022;
    let drawn = min(min(corner, diamond), ring) * size;
    let ink = 1.0 - smoothstep(-pixel, pixel, drawn);
    let shown = mix(ink, 0.34, smoothstep(0.02, 0.07, pixel));
    var color = mix(vec3<f32>(0.62, 0.62, 0.57), vec3<f32>(0.018, 0.07, 0.30), shown);
    color *= 1.0 + (speckle(floor(uv / size)) - 0.5) * 0.1;
    let edge = min(0.5 - folded.x, 0.5 - folded.y) * size;
    return mix(color, vec3<f32>(0.2, 0.19, 0.17), seam(edge, 0.003, pixel));
}

fn diagonal_grey(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let turned_uv = vec2<f32>(uv.x + uv.y, uv.y - uv.x) * 0.7071;
    let piece = pieces(turned_uv, vec2<f32>(0.3, 0.3), 0.0);
    let color = albedo * (1.0 + (piece.x - 0.5) * 0.22 * piece.w) * granite_grain(uv);
    return color * (1.0 - 0.4 * seam(piece.z, 0.004, pixel_size(uv)));
}

fn grooved(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let pixel = pixel_size(uv);
    let piece = pieces(uv, vec2<f32>(0.5, 0.5), 0.0);
    let groove = abs(fract(uv.x / 0.07) - 0.5) * 0.07;
    let cut = seam(groove, 0.009, pixel) * step(0.06, piece.z);
    let color = albedo * (1.0 + (piece.x - 0.5) * 0.14 * piece.w) * granite_grain(uv);
    return color * (1.0 - 0.55 * cut) * (1.0 - 0.45 * seam(piece.z, 0.005, pixel));
}

fn rosy_setts(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let wobble = vec2<f32>(noise(uv / 0.21), noise(uv / 0.17 + vec2<f32>(5.0, 9.0))) * 0.02;
    let piece = pieces(uv + wobble, vec2<f32>(0.18, 0.12), 0.5);
    var color = albedo * (0.68 + 0.64 * mix(0.5, piece.x, piece.w));
    color = mix(color, color * vec3<f32>(0.86, 1.02, 1.14), smoothstep(0.6, 0.95, piece.y) * piece.w);
    color *= granite_grain(uv) * mix(1.0, 0.72 + 0.28 * smoothstep(0.008, 0.035, piece.z), piece.w);
    color *= 1.0 + (noise(uv / 1.6) - 0.5) * 0.3;
    return color * (1.0 - 0.7 * seam(piece.z, 0.012, pixel_size(uv)));
}

fn herringbone(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let unit = 0.1;
    let at = uv / unit;
    let cell = floor(at);
    let turn = i32(((cell.x - cell.y) % 4.0 + 4.0) % 4.0);
    var low = cell;
    var size = vec2<f32>(2.0, 1.0);
    if turn < 2 {
        low.x -= f32(turn);
    } else {
        size = vec2<f32>(1.0, 2.0);
        low.y -= f32(3 - turn);
    }
    let inside = at - low;
    let edge = min(min(inside.x, size.x - inside.x), min(inside.y, size.y - inside.y)) * unit;
    let pixel = pixel_size(uv);
    let shown = 1.0 - smoothstep(0.03, 0.09, pixel);
    let color = albedo * (1.0 + (speckle(low) - 0.5) * 0.3 * shown) * granite_grain(uv)
        * (1.0 + (noise(uv / 1.4) - 0.5) * 0.3);
    return color * (1.0 - 0.5 * seam(edge, 0.004, pixel));
}

fn road_concrete(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let pixel = pixel_size(uv);
    let joint = abs(fract(uv.x / 4.0) - 0.5) * 4.0;
    let slab = speckle(vec2<f32>(floor(uv.x / 4.0 + 0.5), 4.0));
    let patch_here = smoothstep(0.7, 0.9, noise(uv / vec2<f32>(2.1, 1.1) + vec2<f32>(13.0, 2.0)));
    var color = albedo * (0.9 + 0.2 * slab) * (1.0 + (noise(uv / 0.5) - 0.5) * 0.22) * granite_grain(uv);
    color *= 1.0 - 0.14 * patch_here * (1.0 - smoothstep(0.1, 0.4, pixel));
    let crack = abs(noise(uv / 1.1 + vec2<f32>(3.0, 8.0)) - 0.5) * 1.1;
    color *= 1.0 - 0.3 * seam(crack, 0.004, pixel);
    return color * (1.0 - 0.55 * seam(joint, 0.012, pixel));
}

fn rock_stone(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let pixel = pixel_size(uv);
    let fine = 1.0 - smoothstep(0.01, 0.06, pixel);
    let speck = (speckle(floor(uv / 0.03)) - 0.5) * 0.35 * fine;
    let broad = (noise(uv / 0.45) - 0.5) * 0.5 + (noise(uv / 1.7) - 0.5) * 0.3;
    let pale = smoothstep(0.66, 0.86, noise(uv / 0.8 + vec2<f32>(19.0, 3.0)));
    return mix(albedo * (1.0 + speck + broad), albedo * 2.1, pale * 0.35);
}

fn arcs(uv: vec2<f32>, span: f32, size: vec2<f32>) -> vec4<f32> {
    let column = floor(uv.x / span);
    let across = uv.x - (column + 0.5) * span;
    let lifted = uv.y - sqrt(max(span * span * 0.5 - across * across, 0.0));
    let at = vec2<f32>(across + column * 17.0, lifted);
    return pieces(at, size, 0.37);
}

fn fan_setts(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let piece = arcs(uv, 1.7, vec2<f32>(0.13, 0.11));
    var color = albedo * (0.8 + 0.4 * mix(0.5, piece.x, piece.w));
    color = mix(color, color * vec3<f32>(1.14, 0.94, 0.82), smoothstep(0.55, 0.95, piece.y) * piece.w);
    color *= granite_grain(uv) * (1.0 + (noise(uv / 1.8) - 0.5) * 0.35);
    return color * (1.0 - 0.45 * seam(piece.z, 0.007, pixel_size(uv)));
}

fn arc_mosaic(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let piece = arcs(uv, 2.2, vec2<f32>(0.075, 0.065));
    var color = albedo * (0.8 + 0.4 * mix(0.5, piece.x, piece.w));
    color *= granite_grain(uv) * (1.0 + (noise(uv / 1.3) - 0.5) * 0.3 + (noise(uv / 5.0) - 0.5) * 0.2);
    return color * (1.0 - 0.45 * seam(piece.z, 0.006, pixel_size(uv)));
}

fn wet_concrete(uv: vec2<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let damp = smoothstep(0.35, 0.65, noise(uv / vec2<f32>(2.6, 0.9)));
    let color = albedo * (1.0 + (noise(uv / 0.4) - 0.5) * 0.18) * granite_grain(uv);
    return mix(color, color * vec3<f32>(0.62, 0.55, 0.42), damp);
}

fn paving(material: u32, uv: vec2<f32>, albedo: vec3<f32>, surface: f32) -> vec3<f32> {
    switch material {
        case PINK_GRANITE: {
            return pink_granite(uv, albedo);
        }
        case SQUARE_BORDER: {
            return square_border(uv);
        }
        case AZULEJO: {
            return azulejo(uv);
        }
        case DIAGONAL_GREY: {
            return diagonal_grey(uv, albedo);
        }
        case GROOVED: {
            return grooved(uv, albedo);
        }
        case ROSY_SETTS: {
            return rosy_setts(uv, albedo);
        }
        case HERRINGBONE: {
            return herringbone(uv, albedo);
        }
        case ROAD_CONCRETE: {
            return road_concrete(uv, albedo);
        }
        case FAN_SETTS: {
            return fan_setts(uv, albedo);
        }
        case ARC_MOSAIC: {
            return arc_mosaic(uv, albedo);
        }
        case WET_CONCRETE: {
            return wet_concrete(uv, albedo);
        }
        case ROAD_PAINT: {
            return road_paint(uv, albedo);
        }
        case WEATHERED_METAL: {
            return weathered_metal(uv, albedo);
        }
        case GRIME: {
            return albedo;
        }
        case ROCK: {
            return rock_stone(uv, albedo);
        }
        default: {
            return albedo * surface;
        }
    }
}
