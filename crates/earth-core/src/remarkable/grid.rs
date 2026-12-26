use glam::DVec3;

use super::description::{Material, Reach};
use super::shapes::{Builder, Paint, Place};
use crate::buildings::SurfaceColor;

const RAIL_HEIGHT_M: f64 = 1.05;
const RAIL_SET_IN: f64 = 0.12;
const HANDRAIL_M: f64 = 0.07;
const SOFFIT_DROP_M: f64 = 0.02;

pub(super) struct Grid {
    pub u: [f64; 2],
    pub face: f64,
    pub depth: f64,
    pub z: f64,
    pub rows: u32,
    pub row_height: f64,
    pub cell_width: f64,
    pub fin: f64,
    pub slab: f64,
    pub glass: SurfaceColor,
    pub rail: SurfaceColor,
}

fn room_seed(row: u32, column: u32, face: f64) -> f32 {
    let mixed = (row.wrapping_mul(7_919) ^ column.wrapping_mul(104_729))
        .wrapping_add(face.to_bits() as u32 >> 3)
        .wrapping_mul(2_654_435_761);
    (mixed >> 16) as f32 / 65_536.0
}

impl Grid {
    pub fn cells(&self) -> (u32, f64) {
        let length = self.u[1] - self.u[0];
        let count = (length / self.cell_width).round().max(1.0);
        (count as u32, length / count)
    }

    pub fn build(&self, builder: &mut Builder, place: &Place, paint: Paint, detail: Reach) {
        let (count, cell) = self.cells();
        let back = self.face + self.depth;
        let span = [self.face.min(back), self.face.max(back)];
        let top = self.z + f64::from(self.rows) * self.row_height;
        let is_solid = builder.is_solid;
        for row in 0..=self.rows {
            let level = self.z + f64::from(row) * self.row_height;
            builder.block(
                place,
                paint,
                [self.u[0], self.u[1]],
                span,
                [level - self.slab / 2.0, level + self.slab / 2.0],
            );
        }
        builder.is_solid = false;
        for column in 0..=count {
            let middle = self.u[0] + f64::from(column) * cell;
            builder.block(
                place,
                paint,
                [middle - self.fin / 2.0, middle + self.fin / 2.0],
                span,
                [self.z, top],
            );
        }
        for row in 0..self.rows {
            for column in 0..count {
                let level = self.z + f64::from(row) * self.row_height;
                let left = self.u[0] + f64::from(column) * cell + self.fin / 2.0;
                let room = Room {
                    u: [left, left + cell - self.fin],
                    z: [
                        level + self.slab / 2.0,
                        level + self.row_height - self.slab / 2.0,
                    ],
                    seed: room_seed(row, column, self.face),
                };
                self.room(builder, place, paint, &room, detail);
            }
        }
        builder.is_solid = is_solid;
    }

    fn room(&self, builder: &mut Builder, place: &Place, paint: Paint, room: &Room, detail: Reach) {
        let back = self.face + self.depth;
        let outward = DVec3::Y * -self.depth.signum();
        let [left, right] = room.u;
        let [floor, ceiling] = room.z;
        let (width, height) = ((right - left) as f32, (ceiling - floor) as f32);
        let pane = |u: f64, z: f64, across: f32, up: f32| {
            (DVec3::new(u, back, z), [across, up, width, room.seed])
        };
        builder.face(
            place,
            paint.with(Material::Room, self.glass),
            &[
                pane(left, floor, 0.0, 0.0),
                pane(right, floor, width, 0.0),
                pane(right, ceiling, width, height),
                pane(left, ceiling, 0.0, height),
            ],
            outward,
        );
        let under = ceiling - SOFFIT_DROP_M;
        let soffit =
            |u: f64, v: f64, inward: f32| (DVec3::new(u, v, under), [inward, 0.0, 0.0, room.seed]);
        builder.face(
            place,
            paint.with(Material::Soffit, paint.color),
            &[
                soffit(left, back, 0.0),
                soffit(right, back, 0.0),
                soffit(right, self.face, 1.0),
                soffit(left, self.face, 1.0),
            ],
            -DVec3::Z,
        );
        if detail > Reach::Near {
            return;
        }
        let line = self.face + self.depth * RAIL_SET_IN;
        let rail = floor + RAIL_HEIGHT_M;
        builder.plain(
            place,
            paint.with(Material::Glass, self.rail),
            &[
                DVec3::new(left, line, floor),
                DVec3::new(right, line, floor),
                DVec3::new(right, line, rail),
                DVec3::new(left, line, rail),
            ],
            outward,
        );
        builder.block(
            place,
            paint,
            [left, right],
            [line - HANDRAIL_M / 2.0, line + HANDRAIL_M / 2.0],
            [rail, rail + HANDRAIL_M],
        );
    }
}

struct Room {
    u: [f64; 2],
    z: [f64; 2],
    seed: f32,
}
