use glam::{DVec2, DVec3};

use super::{NO_JUNCTION_M, Section, StreetSurface};

pub(super) const VERGE_BIT: u32 = 1 << 6;
pub(super) const RIGHT_BIT: u32 = 1 << 7;
pub(super) const YIELD_BIT: u32 = 1 << 24;

#[derive(Clone, Copy)]
pub(super) struct Ribbon {
    pub surface: StreetSurface,
    pub draw_order: u8,
    pub paint: u32,
    pub look: u32,
}

pub(super) struct Edge {
    pub position: DVec3,
    pub side: DVec2,
    pub half_width_m: f64,
    pub along_m: f64,
    pub clearance_m: [f64; 2],
    pub ribbon: Ribbon,
}

#[derive(Clone, Copy)]
pub(super) struct Rail {
    pub across_m: f64,
    pub height_m: f64,
}

#[derive(Default)]
pub(super) struct Mesh {
    pub edges: Vec<Edge>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn extrude(
        &mut self,
        ribbon: Ribbon,
        sections: &[Section],
        along: &[f64],
        junctions: &[(usize, f64, f64)],
        rails: impl Fn(usize) -> Vec<Rail>,
    ) {
        let from_m = along[0];
        let none = (
            from_m - NO_JUNCTION_M,
            along[along.len() - 1] + NO_JUNCTION_M,
        );
        let after = |start: usize| {
            let previous = junctions
                .iter()
                .filter(|(index, _, _)| *index <= start)
                .map(|(_, at, gap)| at + gap)
                .fold(none.0, f64::max);
            let next = junctions
                .iter()
                .filter(|(index, _, _)| *index > start)
                .map(|(_, at, gap)| at - gap)
                .fold(none.1, f64::min);
            (previous, next)
        };
        let (mut previous, mut next) = after(0);
        let mut count = self.push(ribbon, &sections[0], along[0], (previous, next), &rails(0));
        for index in 1..sections.len() {
            let here = rails(index);
            self.push(
                ribbon,
                &sections[index],
                along[index],
                (previous, next),
                &here,
            );
            let last = self.edges.len() as u32;
            self.join(last - 2 * count, last - count, count);
            let is_junction = junctions.iter().any(|(at, _, _)| *at == index);
            if is_junction && index + 1 < sections.len() {
                (previous, next) = after(index);
                count = self.push(
                    ribbon,
                    &sections[index],
                    along[index],
                    (previous, next),
                    &here,
                );
            }
        }
    }

    pub fn strip(&mut self, ribbon: Ribbon, ends: [(&Section, f64, [Rail; 2]); 2]) {
        let none = (-NO_JUNCTION_M, f64::MAX);
        for (section, along, rails) in ends {
            self.push(ribbon, section, along, none, &rails);
        }
        let last = self.edges.len() as u32;
        self.join(last - 4, last - 2, 2);
    }

    fn push(
        &mut self,
        ribbon: Ribbon,
        section: &Section,
        along_m: f64,
        (previous, next): (f64, f64),
        rails: &[Rail],
    ) -> u32 {
        let clearance_m =
            [along_m - previous, next - along_m].map(|clearance| clearance.min(NO_JUNCTION_M));
        self.edges.extend(rails.iter().map(|rail| {
            let is_right = rail.across_m < 0.0;
            let side = if is_right {
                -section.side
            } else {
                section.side
            };
            let look = ribbon.look
                | if is_right { RIGHT_BIT } else { 0 }
                | if section.yields { YIELD_BIT } else { 0 };
            Edge {
                position: section.position.extend(rail.height_m),
                side,
                half_width_m: rail.across_m.abs(),
                along_m,
                clearance_m,
                ribbon: Ribbon { look, ..ribbon },
            }
        }));
        rails.len() as u32
    }

    fn join(&mut self, first: u32, second: u32, count: u32) {
        for lane in 0..count - 1 {
            let corners = [first + lane, first + lane + 1, second + lane];
            let rest = [second + lane, first + lane + 1, second + lane + 1];
            let starts_at_crown = self.edges[(first + lane) as usize].half_width_m == 0.0;
            for mut triangle in [corners, rest] {
                if starts_at_crown {
                    triangle.rotate_left(1);
                }
                self.indices.extend(triangle);
            }
        }
    }
}
