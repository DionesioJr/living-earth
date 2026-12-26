use glam::DVec2;

use super::super::{MeshBuilder, SHORTEST_WALL_M};
use super::{House, Panel, Role};

impl MeshBuilder {
    pub(super) fn add_house_plinth(&mut self, house: &House, body: &[DVec2], wall: &Panel) {
        let panel = Panel {
            role: Role::Blind,
            finish: wall.finish,
            color: wall.color,
        };
        let floor = house.look.ground;
        for (index, start) in body.iter().enumerate() {
            let end = body[(index + 1) % body.len()];
            let along = end - *start;
            if along.length() < SHORTEST_WALL_M {
                continue;
            }
            let outward = DVec2::new(along.y, -along.x).normalize();
            self.add_panel(
                house,
                [*start, end],
                house.foot,
                [floor; 2],
                outward,
                &panel,
            );
        }
    }
}
