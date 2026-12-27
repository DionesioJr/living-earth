use naga::valid::{Capabilities, ValidationFlags, Validator};

use super::SOURCE;
use crate::layers::shadows;

fn check(name: &str, source: &str) {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
}

fn with_world(source: &str) -> String {
    [
        include_str!("../../shaders/globals.wgsl"),
        include_str!("../../shaders/atmosphere.wgsl"),
        include_str!("../../shaders/sky_view.wgsl"),
        shadows::RECEIVE,
        source,
    ]
    .join("\n")
}

#[test]
fn water_shaders_are_valid() {
    check("sea", &with_world(SOURCE));
    check(
        "terrain",
        &with_world(concat!(
            include_str!("../../shaders/tile.wgsl"),
            include_str!("../../shaders/water_surface.wgsl"),
            include_str!("../../shaders/ocean_surface.wgsl"),
            include_str!("../../shaders/water_color.wgsl"),
            include_str!("../../shaders/inland_water.wgsl"),
            include_str!("../../shaders/ground.wgsl"),
            include_str!("../../shaders/terrain.wgsl")
        )),
    );
    check(
        "finish",
        concat!(
            include_str!("../../shaders/globals.wgsl"),
            include_str!("../../shaders/water_finish.wgsl")
        ),
    );
}

#[test]
fn the_road_lines_shader_is_valid() {
    check(
        "world roads",
        &with_world(include_str!("../../shaders/world_roads.wgsl")),
    );
}
