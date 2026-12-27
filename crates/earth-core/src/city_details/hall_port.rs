use glam::DVec2;

use super::Hall;
use super::builder::{Builder, Color, LAMP_GLASS, PLAIN, PLANKS, WORN};
use super::hall::{Face, face, roof};
use super::mesh::Site;
use super::stroke_font;

const WHITE: Color = [0.70, 0.69, 0.64];
const SHADE: Color = [0.085, 0.085, 0.082];
const FRAME: Color = [0.05, 0.055, 0.06];
const STEEL: Color = [0.33, 0.36, 0.37];
const MULLION: Color = [0.16, 0.18, 0.19];
const GLASS: Color = [0.028, 0.042, 0.05];
const LIT_GLASS: Color = [0.075, 0.07, 0.052];
const TEAL: Color = [0.045, 0.21, 0.22];
const TILE: Color = [0.42, 0.135, 0.045];
const TILE_RIB: Color = [0.33, 0.10, 0.036];
const DECK: Color = [0.19, 0.095, 0.042];
const CHAIR: Color = [0.03, 0.07, 0.17];
const INK: Color = [0.02, 0.025, 0.05];
const MURAL: [Color; 6] = [
    [0.03, 0.085, 0.23],
    [0.30, 0.07, 0.05],
    [0.42, 0.25, 0.05],
    [0.045, 0.17, 0.12],
    [0.19, 0.06, 0.16],
    [0.05, 0.17, 0.29],
];

const PILLAR_SPACING_M: f64 = 5.6;
const PILLAR_M: f64 = 0.55;
const COLONNADE_M: f64 = 1.45;
const GROUND_HEAD_M: f64 = 3.6;
const UPPER_FLOOR_M: f64 = 4.1;
const SOFFIT_DROP_M: f64 = 1.1;
const DECK_M: f64 = 4.2;

impl Face<'_> {
    fn pane(&mut self, [u0, u1]: [f64; 2], [v0, v1]: [f64; 2], depth: f64, color: Color) {
        let material = if color == LIT_GLASS {
            LAMP_GLASS
        } else {
            PLAIN
        };
        self.sheet(
            &[[u0, v0], [u1, v0], [u1, v1], [u0, v1]],
            depth,
            color,
            material,
        );
    }

    fn glazing(&mut self, [u0, u1]: [f64; 2], [v0, v1]: [f64; 2], depth: f64, color: Color) {
        self.pane([u0, u1], [v0, v1], depth, color);
        let columns = ((u1 - u0) / 1.1).round().max(1.0);
        for column in 0..=columns as usize {
            let u = u0 + (u1 - u0) * column as f64 / columns;
            self.rod([u, v0], [u, v1], 0.035, depth + 0.03, MULLION);
        }
        for v in [v0, v0 + (v1 - v0) * 0.76, v1] {
            self.rod([u0, v], [u1, v], 0.035, depth + 0.035, MULLION);
        }
    }

    fn level(
        &mut self,
        [u0, u1]: [f64; 2],
        height: f64,
        [near, far]: [f64; 2],
        color: Color,
        material: u8,
    ) {
        let quad = [
            self.point(u0, height, near),
            self.point(u1, height, near),
            self.point(u1, height, far),
            self.point(u0, height, far),
        ];
        self.builder.quad(quad, color, material);
    }

    fn write(&mut self, text: &str, centre: f64, baseline: f64, cap: f64, depth: f64) {
        let start = DVec2::new(centre - stroke_font::width(text, cap) / 2.0, baseline);
        for [from, to] in stroke_font::segments(text, start, cap) {
            self.rod(from.to_array(), to.to_array(), cap * 0.085, depth, INK);
        }
    }

    fn emblem(&mut self, centre: f64, base: f64, depth: f64) {
        for (index, color) in MURAL.iter().enumerate() {
            let turn = index as f64 / MURAL.len() as f64 * std::f64::consts::TAU;
            let next = turn + std::f64::consts::TAU / MURAL.len() as f64;
            let at = |angle: f64, radius: f64| {
                [centre + radius * angle.cos(), base + radius * angle.sin()]
            };
            self.sheet(
                &[[centre, base], at(turn, 0.62), at(next, 0.48)],
                depth,
                *color,
                PLAIN,
            );
        }
    }

    fn gable(&mut self, width: f64, eaves: f64, rise: f64, depth: f64) {
        let apex = [width / 2.0, eaves + rise];
        self.sheet(&[[0.0, eaves], [width, eaves], apex], depth, WHITE, WORN);
        self.rod([0.0, eaves], apex, 0.14, depth + 0.05, STEEL);
        self.rod(apex, [width, eaves], 0.14, depth + 0.05, STEEL);
    }

    fn port_front(&mut self, width: f64, eaves: f64, rise: f64) {
        self.pane([0.0, width], [0.0, eaves], 0.06, WHITE);
        self.glazing([0.8, width - 0.8], [0.3, GROUND_HEAD_M], 0.1, LIT_GLASS);
        self.slab([0.0, width], [GROUND_HEAD_M, UPPER_FLOOR_M], 1.5, FRAME);
        self.glazing(
            [1.2, width - 1.2],
            [UPPER_FLOOR_M + 0.1, eaves - 1.2],
            0.12,
            TEAL,
        );
        self.pane(
            [0.5, width - 0.5],
            [UPPER_FLOOR_M, UPPER_FLOOR_M + 1.0],
            1.48,
            TEAL,
        );
        self.rod(
            [0.5, UPPER_FLOOR_M + 1.04],
            [width - 0.5, UPPER_FLOOR_M + 1.04],
            0.05,
            1.52,
            STEEL,
        );
        for post in 0..=10 {
            let u = 0.5 + (width - 1.0) * f64::from(post) / 10.0;
            self.rod(
                [u, UPPER_FLOOR_M],
                [u, UPPER_FLOOR_M + 1.04],
                0.03,
                1.51,
                STEEL,
            );
        }
        for u in [0.0, width - 0.75] {
            self.slab([u, u + 0.75], [0.0, eaves], 1.6, WHITE);
        }
        self.slab([0.0, width], [eaves - 0.45, eaves], 0.45, WHITE);
        self.gable(width, eaves, rise, 0.4);
        let cap = 1.0;
        let middle = width / 2.0 + 0.6;
        self.write("PORTO", middle, eaves + 0.3, cap, 0.45);
        self.write("ARMAZÉNS DO", middle, eaves + 1.55, 0.42, 0.45);
        self.emblem(
            middle - stroke_font::width("PORTO", cap) / 2.0 - 1.0,
            eaves + 0.9,
            0.45,
        );
        self.deck(width);
    }

    fn deck(&mut self, width: f64) {
        self.level([0.6, width - 0.6], 0.3, [0.0, DECK_M], DECK, PLANKS);
        let edge = [
            self.point(0.6, 0.0, DECK_M),
            self.point(width - 0.6, 0.0, DECK_M),
            self.point(width - 0.6, 0.3, DECK_M),
            self.point(0.6, 0.3, DECK_M),
        ];
        self.builder.quad(edge, DECK, PLANKS);
        let tables = ((width - 3.0) / 2.6) as usize;
        for index in 0..tables {
            let u = 2.0 + 2.6 * index as f64;
            let depth = if index % 2 == 0 { 2.0 } else { 3.2 };
            self.seat([u, depth], 0.36, 1.04, STEEL);
            for side in [-0.6, 0.6] {
                self.seat([u + side, depth], 0.21, 0.75, CHAIR);
            }
        }
    }

    fn seat(&mut self, [u, depth]: [f64; 2], half: f64, top: f64, color: Color) {
        let foot = self.point(u, 0.3, depth);
        self.builder.beam(
            [foot, foot.moved(self.along * 0.05)],
            0.05,
            top - 0.34,
            STEEL,
            PLAIN,
        );
        self.level(
            [u - half, u + half],
            top,
            [depth - half, depth + half],
            color,
            WORN,
        );
    }

    fn port_side(&mut self, length: f64, eaves: f64, has_murals: bool) {
        let soffit = eaves - SOFFIT_DROP_M;
        self.pane([0.0, length], [0.0, eaves], 0.06, WHITE);
        let bays = (length / PILLAR_SPACING_M).round().max(1.0);
        let bay = length / bays;
        for index in 0..bays as usize {
            let start = bay * index as f64;
            let [from, to] = [start + PILLAR_M / 2.0, start + bay - PILLAR_M / 2.0];
            self.pane([from, to], [0.0, GROUND_HEAD_M], 0.08, SHADE);
            if has_murals && index % 3 == 1 {
                self.mural([from + 0.2, to - 0.2], index);
            } else {
                self.glazing([from + 0.3, to - 0.3], [0.15, 3.2], 0.12, LIT_GLASS);
            }
            let centre = start + bay / 2.0;
            let color = if index % 4 == 0 { LIT_GLASS } else { GLASS };
            self.slab(
                [centre - 1.25, centre + 1.25],
                [UPPER_FLOOR_M + 0.55, soffit - 0.25],
                0.14,
                WHITE,
            );
            self.glazing(
                [centre - 1.1, centre + 1.1],
                [UPPER_FLOOR_M + 0.7, soffit - 0.4],
                0.17,
                color,
            );
        }
        self.slab([0.0, length], [GROUND_HEAD_M, UPPER_FLOOR_M], 0.3, FRAME);
        for index in 0..=bays as usize {
            let u = (bay * index as f64).clamp(PILLAR_M / 2.0, length - PILLAR_M / 2.0);
            self.column_at(u, soffit);
        }
        self.level([0.0, length], soffit, [0.0, COLONNADE_M], WHITE, WORN);
        let fascia = [
            self.point(0.0, soffit, COLONNADE_M),
            self.point(length, soffit, COLONNADE_M),
            self.point(length, eaves, COLONNADE_M),
            self.point(0.0, eaves, COLONNADE_M),
        ];
        self.builder.quad(fascia, WHITE, WORN);
        self.level([0.0, length], eaves, [0.0, COLONNADE_M], WHITE, WORN);
        self.rod(
            [0.0, eaves - 0.12],
            [length, eaves - 0.12],
            0.07,
            COLONNADE_M + 0.04,
            STEEL,
        );
    }

    fn column_at(&mut self, u: f64, top: f64) {
        let half = PILLAR_M / 2.0;
        let near = COLONNADE_M - PILLAR_M;
        let corners = [
            [u - half, near],
            [u + half, near],
            [u + half, COLONNADE_M],
            [u - half, COLONNADE_M],
        ];
        for index in 0..4 {
            let [a, b] = [corners[index], corners[(index + 1) % 4]];
            let quad = [
                self.point(a[0], 0.0, a[1]),
                self.point(b[0], 0.0, b[1]),
                self.point(b[0], top, b[1]),
                self.point(a[0], top, a[1]),
            ];
            self.builder.quad(quad, WHITE, WORN);
        }
        for side in [-1.0, 1.0] {
            let depth = COLONNADE_M - half;
            let brace = [
                self.point(u, top - 1.25, depth),
                self.point(u + side * 0.95, top, depth),
            ];
            self.builder.beam(brace, 0.34, 0.3, WHITE, WORN);
        }
    }

    fn mural(&mut self, [from, to]: [f64; 2], seed: usize) {
        self.pane(
            [from, to],
            [0.2, 3.3],
            0.11,
            MURAL[(seed * 5) % MURAL.len()],
        );
        for index in 0..44 {
            let mix = seed * 31 + index * 17;
            let u = from + (to - from - 0.7) * ((mix * 37) % 101) as f64 / 101.0;
            let v = 0.3 + 2.3 * ((mix * 53) % 97) as f64 / 97.0;
            let size = 0.18 + 0.55 * ((mix * 11) % 13) as f64 / 13.0;
            let lean = if index % 2 == 0 {
                size * 0.5
            } else {
                -size * 0.2
            };
            self.sheet(
                &[
                    [u, v],
                    [u + size, v + lean.max(0.0) * 0.4],
                    [u + size * 0.5 + lean * 0.3, v + size],
                ],
                0.12 + index as f64 * 0.0005,
                MURAL[(mix + 2) % MURAL.len()],
                PLAIN,
            );
        }
    }
}

pub(super) fn build(builder: &mut Builder, site: &Site, hall: &Hall) {
    let flat = site.flatten(&hall.corners);
    let [front_left, front_right, back_right, back_left] = [flat[0], flat[1], flat[2], flat[3]];
    let ground = site.ground((front_left + front_right) / 2.0);
    let width = front_left.distance(front_right);
    face(builder, [front_left, front_right], ground).port_front(width, hall.eaves_m, hall.rise_m);
    face(builder, [front_right, back_right], ground).port_side(
        front_right.distance(back_right),
        hall.eaves_m,
        true,
    );
    face(builder, [back_left, front_left], ground).port_side(
        back_left.distance(front_left),
        hall.eaves_m,
        false,
    );
    let mut back = face(builder, [back_right, back_left], ground);
    back.pane([0.0, width], [0.0, hall.eaves_m], 0.06, WHITE);
    back.glazing(
        [1.0, width - 1.0],
        [UPPER_FLOOR_M, hall.eaves_m - 1.2],
        0.12,
        GLASS,
    );
    back.gable(width, hall.eaves_m, hall.rise_m, 0.4);
    let outline = [front_left, front_right, back_right, back_left];
    roof(builder, hall, outline, ground, [TILE, TILE_RIB]);
}
