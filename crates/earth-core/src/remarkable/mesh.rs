use glam::{DVec2, DVec3};

use super::columns::{self, Column};
use super::description::{Material, Part, Reach, Remarkable, Shape};
use super::grid::Grid;
use super::lettering::{self, Sign};
use super::shapes::{Builder, Paint, Place, RemarkableVertex};
use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;

const GLAZING_FRAME_M: f64 = 0.045;
const HANDRAIL_M: f64 = 0.07;
const DOOR_HEAD_M: f64 = 3.2;

pub struct RemarkableMesh {
    pub center: DVec3,
    pub axes: [DVec3; 3],
    pub vertices: Vec<RemarkableVertex>,
    pub indices: Vec<u32>,
    pub glass_from: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct SolidCorner {
    pub at: DVec2,
    pub ground: f64,
    pub above: f64,
}

fn tile_frame(tile: TileId) -> EnuFrame {
    let bounds = tile.bounds();
    Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame()
}

fn place_of(frame: &EnuFrame, building: &Remarkable, ground_m: &dyn Fn(f64, f64) -> f64) -> Place {
    let [longitude, latitude] = building.anchor;
    let position = Geodetic::new(latitude, longitude, 0.0).to_ecef();
    let (sin, cos) = building.heading.to_radians().sin_cos();
    Place {
        anchor: frame.from_ecef(position).truncate(),
        along: DVec2::new(sin, cos),
        across: DVec2::new(cos, -sin),
        ground: ground_m(latitude, longitude).max(building.base_m),
    }
}

impl RemarkableMesh {
    pub fn build(
        tile: TileId,
        buildings: &[&Remarkable],
        detail: Reach,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Self {
        let frame = tile_frame(tile);
        let mut builder = Builder::default();
        for building in buildings {
            let place = place_of(&frame, building, ground_m);
            for part in building.parts.iter().filter(|part| part.reach >= detail) {
                add(&mut builder, &place, part, detail);
            }
        }
        let glass_from = builder.indices.len() as u32;
        builder.indices.append(&mut builder.glass);
        Self {
            center: frame.origin,
            axes: [frame.east, frame.north, frame.up],
            vertices: builder.vertices,
            indices: builder.indices,
            glass_from,
        }
    }
}

pub fn solid_bodies(
    tile: TileId,
    buildings: &[&Remarkable],
    ground_m: &dyn Fn(f64, f64) -> f64,
) -> Vec<Vec<[SolidCorner; 3]>> {
    let frame = tile_frame(tile);
    let mut bodies = Vec::new();
    for building in buildings {
        let place = place_of(&frame, building, ground_m);
        let mut builder = Builder::default();
        for part in building.parts.iter().filter(|part| part.is_solid) {
            builder.is_solid = true;
            builder.bodies.push(Vec::new());
            add(&mut builder, &place, part, Reach::Far);
        }
        bodies.extend(builder.bodies.into_iter().map(|body| {
            body.into_iter()
                .map(|triangle| {
                    triangle.map(|corner| SolidCorner {
                        at: corner.truncate(),
                        ground: place.ground,
                        above: corner.z,
                    })
                })
                .collect()
        }));
    }
    bodies
}

fn add(builder: &mut Builder, place: &Place, part: &Part, detail: Reach) {
    let paint = Paint {
        material: part.material,
        color: part.color,
        is_floating: part.is_floating,
        lean: part.lean,
    };
    match &part.shape {
        Shape::Box { u, v, z } => builder.block(place, paint, *u, *v, *z),
        Shape::Loft { bottom, top, z } => {
            let bottom: Vec<DVec3> = bottom.iter().map(|[u, v]| DVec3::new(*u, *v, *z)).collect();
            let top: Vec<DVec3> = top.iter().map(|point| DVec3::from_array(*point)).collect();
            builder.prism(place, paint, &bottom, &top);
        }
        Shape::Drum {
            at,
            radius,
            z,
            sides,
        } => {
            let ring = |radius: f64, height: f64| -> Vec<DVec3> {
                (0..*sides)
                    .map(|side| {
                        let angle = f64::from(side) / f64::from(*sides) * std::f64::consts::TAU;
                        (DVec2::from_array(*at) + DVec2::from_angle(angle) * radius).extend(height)
                    })
                    .collect()
            };
            builder.prism(place, paint, &ring(radius[0], z[0]), &ring(radius[1], z[1]));
        }
        Shape::Grid {
            u,
            face,
            depth,
            z,
            rows,
            row_height,
            cell_width,
            fin,
            slab,
            glass,
            rail,
        } => Grid {
            u: *u,
            face: *face,
            depth: *depth,
            z: *z,
            rows: *rows,
            row_height: *row_height,
            cell_width: *cell_width,
            fin: *fin,
            slab: *slab,
            glass: *glass,
            rail: *rail,
        }
        .build(builder, place, paint, detail),
        Shape::Columns {
            at,
            form,
            z,
            radius,
            spread,
        } => {
            let column = Column {
                form: *form,
                z: *z,
                radius: *radius,
                spread: *spread,
            };
            for spot in at {
                columns::build(builder, place, paint, *spot, &column);
            }
        }
        Shape::Glazing {
            from,
            to,
            z,
            bay,
            frame,
        } => {
            let (from, to) = (DVec2::from_array(*from), DVec2::from_array(*to));
            let along = to - from;
            let count = (along.length() / bay).round().max(1.0) as u32;
            let at = |index: u32| from + along * f64::from(index) / f64::from(count);
            let out = DVec2::new(along.y, -along.x).extend(0.0);
            for index in 0..count {
                let (a, b) = (at(index), at(index + 1));
                builder.plain(
                    place,
                    paint,
                    &[
                        a.extend(z[0]),
                        b.extend(z[0]),
                        b.extend(z[1]),
                        a.extend(z[1]),
                    ],
                    out,
                );
            }
            if detail == Reach::Near {
                let metal = paint.with(Material::Matte, *frame);
                for index in 0..=count {
                    let foot = at(index).extend(z[0]);
                    let head = at(index).extend(z[1]);
                    builder.beam(place, metal, [foot, head], [GLAZING_FRAME_M; 2]);
                }
                for height in [DOOR_HEAD_M, z[1] - z[0]] {
                    let (a, b) = (from.extend(z[0] + height), to.extend(z[0] + height));
                    builder.beam(place, metal, [a, b], [GLAZING_FRAME_M; 2]);
                }
            }
        }
        Shape::Slats {
            u,
            v,
            z,
            count,
            width,
        } => {
            let step = (u[1] - u[0] - width) / f64::from((*count).max(2) - 1);
            for index in 0..*count {
                let left = u[0] + f64::from(index) * step;
                builder.block(place, paint, [left, left + width], *v, *z);
            }
        }
        Shape::Rail {
            path,
            z,
            height,
            frame,
        } => {
            for pair in path.windows(2) {
                let (a, b) = (DVec2::from_array(pair[0]), DVec2::from_array(pair[1]));
                let out = DVec2::new(b.y - a.y, a.x - b.x).extend(0.0);
                let top = z + height;
                builder.plain(
                    place,
                    paint,
                    &[a.extend(*z), b.extend(*z), b.extend(top), a.extend(top)],
                    out,
                );
                if detail == Reach::Near {
                    let metal = paint.with(Material::Matte, *frame);
                    builder.beam(
                        place,
                        metal,
                        [a.extend(top), b.extend(top)],
                        [HANDRAIL_M / 2.0; 2],
                    );
                }
            }
        }
        Shape::Walkway { path, width, z } => {
            for pair in path.windows(2) {
                let (a, b) = (DVec2::from_array(pair[0]), DVec2::from_array(pair[1]));
                let Some(along) = (b - a).try_normalize() else {
                    continue;
                };
                let (side, end) = (along.perp() * width / 2.0, along * width / 2.0);
                let corners = [
                    a - end - side,
                    b + end - side,
                    b + end + side,
                    a - end + side,
                ];
                let bottom = corners.map(|corner| corner.extend(z[0]));
                let top = corners.map(|corner| corner.extend(z[1]));
                builder.prism(place, paint, &bottom, &top);
            }
        }
        Shape::Sign {
            text,
            at,
            facing,
            height,
            stroke,
        } => {
            let sign = Sign {
                text,
                at: *at,
                facing: *facing,
                height: *height,
                stroke: *stroke,
            };
            lettering::write(builder, place, paint, &sign);
        }
    }
}
