use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use super::plan::{BARS, FOLIAGE, Head, Opening, Paint, Plan, RAIL_GLASS, Solid, TILES};
use super::walls::ReliefWall;

const WALL: u8 = 0;
const REVEAL: u8 = 1;
const CURVE_STEPS: u32 = 8;
const NO_HOLE: [f32; 4] = [0.0; 4];

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ReliefVertex {
    pub position: [f32; 3],
    pub normal: [i8; 4],
    pub plane: [i8; 4],
    pub at: [f32; 2],
    pub depth: f32,
    pub hole: [f32; 4],
    pub facade: [u32; 4],
    pub color: [u8; 4],
    pub paint: [u8; 4],
}

impl ReliefVertex {
    pub fn is_solid(&self) -> bool {
        let element = self.normal[3] as u8;
        self.plane[3] == 0 && ![RAIL_GLASS, BARS, FOLIAGE].contains(&element)
    }
}

#[derive(Default)]
pub(super) struct Emitter {
    pub vertices: Vec<ReliefVertex>,
    pub indices: Vec<u32>,
    pub casting: Vec<u32>,
    pub smallest_m: f32,
}

#[derive(Clone, Copy)]
struct Surface {
    element: u8,
    paint: Paint,
    hole: [f32; 4],
    casts: bool,
    thickness_m: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Look {
    element: u8,
    paint: Paint,
    casts: bool,
    thickness_m: f32,
    frame: [f32; 2],
}

impl Look {
    pub(super) fn new(element: u8, paint: Paint) -> Self {
        Self {
            element,
            paint,
            casts: false,
            thickness_m: 0.0,
            frame: [0.0; 2],
        }
    }

    pub(super) fn casting(self) -> Self {
        Self {
            casts: true,
            ..self
        }
    }

    pub(super) fn sized(self, thickness_m: f32) -> Self {
        Self {
            thickness_m,
            ..self
        }
    }

    pub(super) fn framed(self, width: f32, height: f32) -> Self {
        Self {
            frame: [width, height],
            ..self
        }
    }
}

struct Frame<'a> {
    wall: &'a ReliefWall,
    offset: Vec3,
}

#[derive(Clone, Copy)]
struct Spot {
    at: Vec2,
    depth: f32,
}

fn spot(u: f32, v: f32, depth: f32) -> Spot {
    Spot {
        at: Vec2::new(u, v),
        depth,
    }
}

fn packed_paint(paint: Paint) -> [u8; 4] {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    match paint {
        Paint::Linear([red, green, blue]) => [byte(red), byte(green), byte(blue), 0],
        Paint::Wall(share) => [byte(share), 0, 0, 255],
    }
}

fn packed_normal(normal: Vec3, extra: u8) -> [i8; 4] {
    let [x, y, z] = normal.to_array().map(|value| (value * 127.0).round() as i8);
    [x, y, z, extra as i8]
}

fn thickness_byte(metres: f32) -> u8 {
    (metres * 100.0).round().clamp(0.0, 127.0) as u8
}

fn head_points(opening: &Opening) -> Vec<Vec2> {
    let [u0, u1] = opening.u;
    let [v0, v1] = opening.v;
    let half = (u1 - u0) / 2.0;
    let middle = u0 + half;
    let (centre, radius) = match opening.head {
        Head::Flat => return vec![Vec2::new(u1, v1), Vec2::new(u0, v1)],
        Head::Round => (Vec2::new(middle, v1 - half.min(v1 - v0 - 0.1)), half),
        Head::Segment => {
            let rise = half * 0.3;
            let radius = (half * half + rise * rise) / (2.0 * rise);
            (Vec2::new(middle, v1 - radius), radius)
        }
    };
    let steepest = (half / radius).clamp(-1.0, 1.0).asin();
    (0..=CURVE_STEPS)
        .map(|step| {
            let angle = steepest - 2.0 * steepest * step as f32 / CURVE_STEPS as f32;
            let mut point = centre + Vec2::new(angle.sin(), angle.cos()) * radius;
            if opening.head == Head::Round {
                let rise = v1 - centre.y;
                point.y = centre.y + angle.cos() * rise;
            }
            point
        })
        .collect()
}

impl Emitter {
    pub(super) fn triangles(&self) -> usize {
        (self.indices.len() + self.casting.len()) / 3
    }

    pub(super) fn mark(&self) -> [usize; 3] {
        [self.vertices.len(), self.indices.len(), self.casting.len()]
    }

    pub(super) fn rewind(&mut self, [vertices, indices, casting]: [usize; 3]) {
        self.vertices.truncate(vertices);
        self.indices.truncate(indices);
        self.casting.truncate(casting);
    }

    fn polygon(&mut self, frame: &Frame, spots: &[Spot], outward: Vec3, surface: Surface) {
        let wall = frame.wall;
        let first = self.vertices.len() as u32;
        let facade = [
            u32::from(wall.facade[0]),
            u32::from(wall.facade[1]),
            u32::from(wall.facade[2]),
            wall.id,
        ];
        let mut corners = [Vec3::ZERO; 3];
        let plane = [packed_normal(
            wall.normal,
            thickness_byte(surface.thickness_m),
        )];
        for (index, spot) in spots.iter().enumerate() {
            let position = wall.point(spot.at.x, spot.at.y, spot.depth) + frame.offset;
            if index < 3 {
                corners[index] = position;
            }
            self.vertices.push(ReliefVertex {
                position: position.to_array(),
                normal: packed_normal(outward, surface.element),
                plane: plane[0],
                at: spot.at.to_array(),
                depth: spot.depth,
                hole: surface.hole,
                facade,
                color: wall.color,
                paint: packed_paint(surface.paint),
            });
        }
        self.stitch(first, spots.len() as u32, corners, outward, surface.casts);
    }

    fn stitch(&mut self, first: u32, count: u32, corners: [Vec3; 3], outward: Vec3, casts: bool) {
        let turn = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
        let is_reversed = turn.dot(outward) < 0.0;
        let indices = if casts {
            &mut self.casting
        } else {
            &mut self.indices
        };
        for index in 1..count - 1 {
            let order = if is_reversed {
                [0, index + 1, index]
            } else {
                [0, index, index + 1]
            };
            indices.extend(order.map(|corner| first + corner));
        }
    }

    fn loose(&mut self, points: &[Vec3], at: &[Vec2], outward: Vec3, look: &Look) {
        let first = self.vertices.len() as u32;
        let [width, height] = look.frame;
        for (position, at) in points.iter().zip(at) {
            self.vertices.push(ReliefVertex {
                position: position.to_array(),
                normal: packed_normal(outward, look.element),
                plane: packed_normal(outward, thickness_byte(look.thickness_m)),
                at: at.to_array(),
                depth: 0.0,
                hole: [0.0, width, 0.0, height],
                facade: [0, 30, 0, 0],
                color: [0; 4],
                paint: packed_paint(look.paint),
            });
        }
        let corners = [points[0], points[1], points[2]];
        self.stitch(first, points.len() as u32, corners, outward, look.casts);
    }

    pub(super) fn triangle(
        &mut self,
        points: [Vec3; 3],
        at: [Vec2; 3],
        outward: Vec3,
        look: &Look,
    ) {
        self.loose(&points, &at, outward, look);
    }

    pub(super) fn quad(&mut self, points: [Vec3; 4], outward: Vec3, look: &Look) {
        let width = points[0].distance(points[1]);
        let height = points[1].distance(points[2]);
        let at = if look.element == TILES || look.frame[0] <= 0.0 {
            [[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]]
        } else {
            let [wide, high] = look.frame;
            [[0.0, 0.0], [wide, 0.0], [wide, high], [0.0, high]]
        };
        self.loose(&points, &at.map(Vec2::from_array), outward, look);
    }

    pub(super) fn block(&mut self, centre: Vec3, [a, b, c]: [Vec3; 3], look: &Look) {
        for (normal, side, rise) in [
            (a, b, c),
            (-a, -b, c),
            (b, -a, c),
            (-b, a, c),
            (c, a, b),
            (-c, -a, b),
        ] {
            let face = centre + normal;
            let points = [
                face - side - rise,
                face + side - rise,
                face + side + rise,
                face - side + rise,
            ];
            self.quad(points, normal.normalize_or_zero(), look);
        }
    }

    fn face(&mut self, frame: &Frame, u: [f32; 2], v: [f32; 2], depth: f32, surface: Surface) {
        if u[1] - u[0] <= 0.001 || v[1] - v[0] <= 0.001 {
            return;
        }
        let spots = [
            spot(u[0], v[0], depth),
            spot(u[1], v[0], depth),
            spot(u[1], v[1], depth),
            spot(u[0], v[1], depth),
        ];
        self.polygon(frame, &spots, frame.wall.normal, surface);
    }

    pub(super) fn wall(&mut self, wall: &ReliefWall, offset: Vec3, plan: &Plan) {
        let frame = Frame { wall, offset };
        let flat = Surface {
            element: WALL,
            paint: Paint::Wall(1.0),
            hole: NO_HOLE,
            casts: false,
            thickness_m: 0.0,
        };
        if wall.is_gable {
            let [apex_along, apex] = wall.tops;
            let spots = [
                spot(wall.span[0], wall.bottom, 0.0),
                spot(wall.span[1], wall.bottom, 0.0),
                spot(apex_along, apex, 0.0),
            ];
            self.polygon(&frame, &spots, wall.normal, flat);
            return;
        }
        self.cut_wall(&frame, plan, flat);
        for opening in &plan.openings {
            self.opening(&frame, opening);
        }
        let smallest = self.smallest_m;
        for solid in plan
            .solids
            .iter()
            .filter(|solid| (solid.u[1] - solid.u[0]).min(solid.v[1] - solid.v[0]) >= smallest)
        {
            self.solid(&frame, solid);
        }
    }

    fn cut_wall(&mut self, frame: &Frame, plan: &Plan, flat: Surface) {
        let wall = frame.wall;
        let lowest_top = wall.tops[0].min(wall.tops[1]);
        let mut breaks: Vec<f32> = plan
            .openings
            .iter()
            .flat_map(|opening| opening.v)
            .chain([wall.bottom, lowest_top])
            .filter(|level| *level >= wall.bottom && *level <= lowest_top)
            .collect();
        breaks.sort_by(f32::total_cmp);
        breaks.dedup_by(|a, b| (*a - *b).abs() < 0.001);
        let mut across: Vec<&Opening> = plan.openings.iter().collect();
        across.sort_by(|a, b| a.u[0].total_cmp(&b.u[0]));
        for band in breaks.windows(2) {
            let (low, high) = (band[0], band[1]);
            let middle = (low + high) / 2.0;
            let mut left = wall.span[0];
            for opening in across
                .iter()
                .filter(|opening| opening.v[0] < middle && opening.v[1] > middle)
            {
                self.face(frame, [left, opening.u[0]], [low, high], 0.0, flat);
                left = opening.u[1];
            }
            self.face(frame, [left, wall.span[1]], [low, high], 0.0, flat);
        }
        if (wall.tops[0] - wall.tops[1]).abs() > 0.005 {
            let highest = if wall.tops[0] > wall.tops[1] {
                spot(wall.span[0], wall.tops[0], 0.0)
            } else {
                spot(wall.span[1], wall.tops[1], 0.0)
            };
            let spots = [
                spot(wall.span[0], lowest_top, 0.0),
                spot(wall.span[1], lowest_top, 0.0),
                highest,
            ];
            self.polygon(frame, &spots, wall.normal, flat);
        }
    }

    fn opening(&mut self, frame: &Frame, opening: &Opening) {
        let [u0, u1] = opening.u;
        let [v0, v1] = opening.v;
        let depth = opening.depth;
        let hole = [u0, u1, v0, v1];
        let head = head_points(opening);
        let mut outline = vec![Vec2::new(u0, v0), Vec2::new(u1, v0)];
        outline.extend(&head);
        let back = Surface {
            element: opening.back,
            paint: opening.paint,
            hole,
            casts: false,
            thickness_m: 0.0,
        };
        let spots: Vec<Spot> = outline
            .iter()
            .map(|point| spot(point.x, point.y, depth))
            .collect();
        self.polygon(frame, &spots, frame.wall.normal, back);
        let reveal = Surface {
            element: REVEAL,
            paint: opening.reveal,
            hole,
            casts: false,
            thickness_m: 0.0,
        };
        let centre = Vec2::new((u0 + u1) / 2.0, (v0 + v1) / 2.0);
        for index in 0..outline.len() {
            let [a, b] = [outline[index], outline[(index + 1) % outline.len()]];
            let along = (b - a).normalize_or_zero();
            let mut inward = along.perp();
            if inward.dot(centre - a) < 0.0 {
                inward = -inward;
            }
            let normal = frame.wall.along_axis * inward.x + frame.wall.up * inward.y;
            let spots = [
                spot(a.x, a.y, 0.0),
                spot(b.x, b.y, 0.0),
                spot(b.x, b.y, depth),
                spot(a.x, a.y, depth),
            ];
            self.polygon(frame, &spots, normal, reveal);
        }
        if opening.head != Head::Flat {
            let flat = Surface {
                element: WALL,
                paint: Paint::Wall(1.0),
                hole: NO_HOLE,
                casts: false,
                thickness_m: 0.0,
            };
            let half = head.len() / 2;
            for index in 0..head.len() - 1 {
                let corner = if index < half { u1 } else { u0 };
                let [a, b] = [head[index], head[index + 1]];
                let spots = [
                    spot(corner, v1, 0.0),
                    spot(a.x, a.y, 0.0),
                    spot(b.x, b.y, 0.0),
                ];
                self.polygon(frame, &spots, frame.wall.normal, flat);
            }
            let spots = [
                spot(u1, v1, 0.0),
                spot(u0, v1, 0.0),
                spot(head[half].x, head[half].y, 0.0),
            ];
            self.polygon(frame, &spots, frame.wall.normal, flat);
        }
    }

    fn solid(&mut self, frame: &Frame, solid: &Solid) {
        let [u0, u1] = solid.u;
        let [v0, v1] = solid.v;
        let [near, far] = solid.out.map(|out| -out);
        let surface = Surface {
            element: solid.element,
            paint: solid.paint,
            hole: solid.hole.unwrap_or(NO_HOLE),
            casts: solid.casts,
            thickness_m: (u1 - u0).min(v1 - v0),
        };
        let along = frame.wall.along_axis;
        let up = frame.wall.up;
        self.face(frame, solid.u, solid.v, far, surface);
        if (near - far).abs() < 0.02 {
            return;
        }
        for (u, outward) in [(u0, -along), (u1, along)] {
            let spots = [
                spot(u, v0, near),
                spot(u, v0, far),
                spot(u, v1, far),
                spot(u, v1, near),
            ];
            self.polygon(frame, &spots, outward, surface);
        }
        for (v, outward) in [(v0, -up), (v1, up)] {
            let spots = [
                spot(u0, v, near),
                spot(u1, v, near),
                spot(u1, v, far),
                spot(u0, v, far),
            ];
            self.polygon(frame, &spots, outward, surface);
        }
    }
}
