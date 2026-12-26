const IRON_FINISH: u32 = 1u;
const STONE_FINISH: u32 = 3u;
const YARD_FINISH: u32 = 3u;
const EARTH_FLOOR: u32 = 0u;
const CEMENT_FLOOR: u32 = 1u;

fn is_yard_surface(role: u32, finish: u32) -> bool {
    return (role == ROOF_ROLE && finish == YARD_FINISH) || (role == GATE_ROLE && finish != 0u);
}

fn yard_floor(surface: ptr<function, Surface>, wall: Wall, ground: u32) {
    let blur = max(wall.footprint.x, wall.footprint.y);
    let patches = value_noise(wall.at * 0.8) - 0.5;
    let grain = (value_noise(wall.at * 6.0) - 0.5) * (1.0 - smoothstep(0.04, 0.2, blur));
    if ground == CEMENT_FLOOR {
        let joint = max(
            repeated(wall.at.x, 0.0, 0.02, 2.0, wall.footprint.x),
            repeated(wall.at.y, 0.0, 0.02, 2.0, wall.footprint.y),
        );
        (*surface).albedo *= (1.0 + 0.3 * patches + 0.25 * grain) * (1.0 - 0.3 * joint);
    } else if ground == EARTH_FLOOR {
        (*surface).albedo *= 1.0 + 0.55 * patches + 0.45 * grain;
    } else {
        let bare = smoothstep(0.62, 0.8, value_noise(wall.at * 0.45 + 19.0));
        (*surface).albedo *= 1.0 + 0.5 * patches + 0.9 * grain;
        (*surface).albedo = mix((*surface).albedo, vec3<f32>(0.26, 0.17, 0.09), bare * 0.7);
    }
}

fn iron_fence(surface: ptr<function, Surface>, wall: Wall) {
    let masonry = 1.0 - covered(wall.at.y, 0.75, 9.0, wall.footprint.y);
    let bars = max(
        repeated(wall.at.x, 0.0, 0.035, 0.13, wall.footprint.x),
        covered(wall.at.y, wall.height_m - 0.12, wall.height_m - 0.04, wall.footprint.y),
    );
    let iron = (*surface).albedo;
    let behind = vec3<f32>(0.045, 0.05, 0.042);
    let open = mix(behind, iron, bars);
    (*surface).albedo = mix(open, vec3<f32>(0.55, 0.52, 0.46), masonry);
}

fn stone_base(surface: ptr<function, Surface>, wall: Wall) {
    let course = floor(wall.at.y / 0.24);
    let shifted = wall.at.x + 0.23 * course;
    let joint = max(
        repeated(wall.at.y, 0.0, 0.025, 0.24, wall.footprint.y),
        repeated(shifted, 0.0, 0.025, 0.46, wall.footprint.x),
    );
    let stone = value_noise(vec2<f32>(floor(shifted / 0.46) * 7.3, course * 3.1));
    let damp = 1.0 - smoothstep(0.0, 0.5 + 0.4 * value_noise(vec2<f32>(wall.at.x * 1.7, 3.0)), wall.at.y);
    (*surface).albedo *= (0.8 + 0.4 * stone) * (1.0 - 0.4 * joint) * (1.0 - 0.3 * damp);
}

fn yard_surface(start: Surface, wall: Wall, role: u32, ground: u32, finish: u32) -> Surface {
    var surface = start;
    surface.material = PLASTER;
    surface.material_m = 2.5;
    if role == ROOF_ROLE {
        yard_floor(&surface, wall, ground);
    } else if finish == IRON_FINISH {
        iron_fence(&surface, wall);
    } else {
        stone_base(&surface, wall);
    }
    return surface;
}
