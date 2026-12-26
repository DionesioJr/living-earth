use bytemuck::{Pod, Zeroable};
use earcut::Earcut;
use glam::{DVec2, DVec3};

use super::description::Material;
use crate::buildings::SurfaceColor;

const CURVE_DIAMETER_M: f64 = 2.0 * 6_371_000.0;
const FLOATS: u8 = 128;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct RemarkableVertex {
    pub position: [f32; 3],
    pub ground: f32,
    pub normal: [i8; 4],
    pub color: [u8; 4],
    pub detail: [f32; 4],
}

#[derive(Clone, Copy)]
pub(super) struct Place {
    pub anchor: DVec2,
    pub along: DVec2,
    pub across: DVec2,
    pub ground: f64,
}

impl Place {
    pub fn flat(&self, local: DVec3) -> DVec2 {
        self.anchor + self.along * local.x + self.across * local.y
    }
}

#[derive(Clone, Copy)]
pub(super) struct Paint {
    pub material: Material,
    pub color: SurfaceColor,
    pub is_floating: bool,
    pub lean: f64,
}

impl Paint {
    pub fn with(self, material: Material, color: SurfaceColor) -> Self {
        Self {
            material,
            color,
            ..self
        }
    }
}

#[derive(Default)]
pub(super) struct Builder {
    pub vertices: Vec<RemarkableVertex>,
    pub indices: Vec<u32>,
    pub glass: Vec<u32>,
    pub bodies: Vec<Vec<[DVec3; 3]>>,
    pub is_solid: bool,
    earcut: Earcut<f64>,
}

pub(super) fn box_corners(u: [f64; 2], v: [f64; 2], z: f64) -> [DVec3; 4] {
    [
        DVec3::new(u[0], v[0], z),
        DVec3::new(u[1], v[0], z),
        DVec3::new(u[1], v[1], z),
        DVec3::new(u[0], v[1], z),
    ]
}

impl Builder {
    pub fn face(&mut self, place: &Place, paint: Paint, points: &[(DVec3, [f32; 4])], out: DVec3) {
        if points.len() < 3 {
            return;
        }
        let leaned: Vec<DVec3> = points
            .iter()
            .map(|(point, _)| *point + DVec3::X * paint.lean * point.z)
            .collect();
        let world = |local: DVec3| place.flat(local).extend(local.z);
        let normal = (1..leaned.len() - 1)
            .map(|index| {
                (world(leaned[index]) - world(leaned[0]))
                    .cross(world(leaned[index + 1]) - world(leaned[0]))
            })
            .sum::<DVec3>()
            .normalize_or_zero();
        if normal == DVec3::ZERO {
            return;
        }
        let outward = place.along * out.x + place.across * out.y;
        let normal = if normal.dot(outward.extend(out.z)) < 0.0 {
            -normal
        } else {
            normal
        };
        let packed = normal
            .extend(0.0)
            .to_array()
            .map(|value| (value * f64::from(i8::MAX)).round() as i8);
        let SurfaceColor([red, green, blue]) = paint.color;
        let floats = if paint.is_floating { FLOATS } else { 0 };
        let first = self.vertices.len() as u32;
        for (local, (_, detail)) in leaned.iter().zip(points) {
            let flat = place.flat(*local);
            let height = local.z - flat.length_squared() / CURVE_DIAMETER_M;
            self.vertices.push(RemarkableVertex {
                position: [flat.x as f32, flat.y as f32, height as f32],
                ground: if paint.is_floating {
                    0.0
                } else {
                    place.ground as f32
                },
                normal: packed,
                color: [red, green, blue, paint.material as u8 | floats],
                detail: *detail,
            });
        }
        let triangles = if points.len() > 4 {
            self.cut(&leaned, normal, place)
        } else {
            (1..points.len() as u32 - 1)
                .flat_map(|index| [0, index, index + 1])
                .collect()
        };
        if self.is_solid {
            let body = self.bodies.last_mut();
            if let Some(body) = body {
                body.extend(triangles.as_chunks::<3>().0.iter().map(|corners| {
                    corners.map(|index| {
                        let local = leaned[index as usize];
                        place.flat(local).extend(local.z)
                    })
                }));
            }
        }
        let target = if paint.material == Material::Glass {
            &mut self.glass
        } else {
            &mut self.indices
        };
        target.extend(triangles.iter().map(|index| first + index));
    }

    fn cut(&mut self, points: &[DVec3], normal: DVec3, place: &Place) -> Vec<u32> {
        let steep = normal.z.abs() < 0.5;
        let flat = points.iter().map(|point| {
            let at = place.flat(*point);
            if steep {
                [at.dot(DVec2::new(-normal.y, normal.x).normalize()), point.z]
            } else {
                [at.x, at.y]
            }
        });
        let mut triangles: Vec<u32> = Vec::new();
        self.earcut.earcut(flat, &[], &mut triangles);
        triangles
    }

    pub fn plain(&mut self, place: &Place, paint: Paint, points: &[DVec3], out: DVec3) {
        let detailed: Vec<(DVec3, [f32; 4])> =
            points.iter().map(|point| (*point, [0.0; 4])).collect();
        self.face(place, paint, &detailed, out);
    }

    pub fn prism(&mut self, place: &Place, paint: Paint, bottom: &[DVec3], top: &[DVec3]) {
        let count = bottom.len().min(top.len());
        if count < 3 {
            return;
        }
        let middle = bottom.iter().chain(top).sum::<DVec3>() / (bottom.len() + top.len()) as f64;
        let centre_of =
            |points: &[DVec3]| points.iter().sum::<DVec3>() / points.len().max(1) as f64;
        for index in 0..count {
            let next = (index + 1) % count;
            let side = [bottom[index], bottom[next], top[next], top[index]];
            let edge = side[1] - side[0];
            let mut out = DVec3::new(edge.y, -edge.x, 0.0);
            if out.dot(centre_of(&side) - middle) < 0.0 {
                out = -out;
            }
            if out == DVec3::ZERO {
                out = centre_of(&side) - middle;
            }
            self.plain(place, paint, &side, out);
        }
        for cap in [bottom, top] {
            self.plain(place, paint, cap, centre_of(cap) - middle);
        }
    }

    pub fn block(&mut self, place: &Place, paint: Paint, u: [f64; 2], v: [f64; 2], z: [f64; 2]) {
        self.prism(
            place,
            paint,
            &box_corners(u, v, z[0]),
            &box_corners(u, v, z[1]),
        );
    }

    pub fn beam(&mut self, place: &Place, paint: Paint, ends: [DVec3; 2], radii: [f64; 2]) {
        const SIDES: usize = 8;
        let axis = (ends[1] - ends[0]).normalize_or_zero();
        let (side, other) = if axis.z.abs() > 0.3 {
            (DVec3::X, DVec3::Y)
        } else {
            let side = DVec3::Z.cross(axis).normalize_or_zero();
            (side, DVec3::Z)
        };
        let ring = |centre: DVec3, radius: f64| -> Vec<DVec3> {
            (0..SIDES)
                .map(|index| {
                    let angle = index as f64 / SIDES as f64 * std::f64::consts::TAU;
                    let (sin, cos) = angle.sin_cos();
                    centre + (side * cos + other * sin) * radius
                })
                .collect()
        };
        self.prism(
            place,
            paint,
            &ring(ends[0], radii[0]),
            &ring(ends[1], radii[1]),
        );
    }
}
