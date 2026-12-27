use glam::DVec2;

use super::builder::{Builder, Color, GRAIN, PLAIN, Point, WORN};
use super::mesh::Site;
use super::{Hall, HallStyle};

const SIGN: &str = include_str!("hall_sign.json");
const SIGN_UNIT: f64 = 100_000.0;

const BEIGE: Color = [0.46, 0.42, 0.30];
const CREAM: Color = [0.72, 0.68, 0.58];
const WHITE: Color = [0.76, 0.76, 0.72];
const SHADE: Color = [0.018, 0.017, 0.016];
const STEEL: Color = [0.42, 0.44, 0.45];
const GLASS: Color = [0.035, 0.065, 0.085];
const CONCRETE: Color = [0.36, 0.34, 0.30];
const ROOF: Color = [0.33, 0.35, 0.36];
const RIB: Color = [0.40, 0.42, 0.43];
const VENT: Color = [0.47, 0.49, 0.50];
const LEAF: Color = [0.045, 0.12, 0.025];
const INKS: [Color; 7] = [
    [0.025, 0.13, 0.32],
    [0.45, 0.12, 0.16],
    [0.07, 0.23, 0.22],
    [0.55, 0.30, 0.045],
    [0.33, 0.14, 0.24],
    [0.30, 0.13, 0.09],
    [0.07, 0.07, 0.08],
];

const SIDE_FRAME_M: f64 = 1.4;
const ROOF_FRAME_M: f64 = 1.1;
const FRAME_DEPTH_M: f64 = 0.7;
const PANEL_DEPTH_M: f64 = 0.55;
const ROOF_PROUD_M: f64 = 0.12;
const RIB_SPACING_M: f64 = 0.75;
const PILLAR_SPACING_M: f64 = 7.5;
const VENT_SIDES: usize = 10;

pub(super) struct Face<'a> {
    pub(super) builder: &'a mut Builder,
    pub(super) origin: DVec2,
    pub(super) along: DVec2,
    pub(super) out: DVec2,
    pub(super) ground: f64,
}

impl Face<'_> {
    pub(super) fn point(&self, u: f64, height: f64, depth: f64) -> Point {
        Point::new(
            self.origin + self.along * u + self.out * depth,
            self.ground,
            height,
        )
    }

    pub(super) fn sheet(&mut self, corners: &[[f64; 2]], depth: f64, color: Color, material: u8) {
        let ring: Vec<DVec2> = corners.iter().map(|at| DVec2::from_array(*at)).collect();
        let place = Face::placer(self.origin, self.along, self.out * depth, self.ground);
        self.builder.polygon(&[ring], &place, color, material);
    }

    pub(super) fn placer(
        origin: DVec2,
        along: DVec2,
        out: DVec2,
        ground: f64,
    ) -> impl Fn(DVec2) -> Point + 'static {
        move |at| Point::new(origin + along * at.x + out, ground, at.y)
    }

    pub(super) fn slab(
        &mut self,
        [u0, u1]: [f64; 2],
        [v0, v1]: [f64; 2],
        depth: f64,
        color: Color,
    ) {
        self.sheet(
            &[[u0, v0], [u1, v0], [u1, v1], [u0, v1]],
            depth,
            color,
            WORN,
        );
        for [a, b] in [
            [[u0, v0], [u0, v1]],
            [[u1, v1], [u1, v0]],
            [[u0, v1], [u1, v1]],
        ] {
            let quad = [
                self.point(a[0], a[1], 0.0),
                self.point(b[0], b[1], 0.0),
                self.point(b[0], b[1], depth),
                self.point(a[0], a[1], depth),
            ];
            self.builder.quad(quad, color, WORN);
        }
    }

    pub(super) fn rod(
        &mut self,
        from: [f64; 2],
        to: [f64; 2],
        half: f64,
        depth: f64,
        color: Color,
    ) {
        let across = (DVec2::from_array(to) - DVec2::from_array(from))
            .normalize_or_zero()
            .perp()
            * half;
        let [a, b] = [DVec2::from_array(from), DVec2::from_array(to)];
        let corners = [a + across, b + across, b - across, a - across].map(|at| at.to_array());
        self.sheet(&corners, depth, color, PLAIN);
    }

    fn front(&mut self, width: f64, eaves: f64, rise: f64) {
        let inner = [SIDE_FRAME_M, width - SIDE_FRAME_M];
        let apex = [width / 2.0, eaves + rise];
        let under = eaves - ROOF_FRAME_M;
        let under_apex = [width / 2.0, apex[1] - ROOF_FRAME_M];
        self.sheet(
            &[[0.0, 0.0], [width, 0.0], [width, eaves], apex, [0.0, eaves]],
            0.05,
            SHADE,
            PLAIN,
        );
        for [u0, u1] in [[0.0, inner[0]], [inner[1], width]] {
            self.slab([u0, u1], [0.0, eaves], FRAME_DEPTH_M, BEIGE);
        }
        for side in [0.0, width] {
            let near = side.clamp(inner[0], inner[1]);
            let band = [[side, eaves], apex, under_apex, [near, under]];
            self.sheet(&band, FRAME_DEPTH_M, BEIGE, WORN);
            self.rod([near, under], under_apex, 0.09, FRAME_DEPTH_M + 0.02, STEEL);
            self.rod(
                [near, 0.0],
                [near, under],
                0.09,
                FRAME_DEPTH_M + 0.02,
                STEEL,
            );
        }
        let tall = under - 0.35;
        let panels = [
            [inner[0] + 0.2, width * 0.31],
            [width * 0.70, inner[1] - 0.2],
        ];
        for panel in panels {
            self.slab(panel, [0.0, tall], PANEL_DEPTH_M, CREAM);
        }
        let glass = [panels[0][1], panels[1][0]];
        let head = tall * 0.71;
        self.sheet(
            &[
                [glass[0], 0.6],
                [glass[1], 0.6],
                [glass[1], head],
                [glass[0], head],
            ],
            0.12,
            GLASS,
            PLAIN,
        );
        self.slab(glass, [head, head + 1.3], 0.2, CREAM);
        for column in 0..=6 {
            let u = glass[0] + (glass[1] - glass[0]) * f64::from(column) / 6.0;
            self.rod([u, 0.6], [u, head], 0.04, 0.16, WHITE);
        }
        for row in 0..=4 {
            let v = 0.6 + (head - 0.6) * f64::from(row) / 4.0;
            self.rod([glass[0], v], [glass[1], v], 0.04, 0.16, WHITE);
        }
        self.sign((panels[0][0] + panels[0][1]) / 2.0, tall * 0.80);
        self.entrance(width, panels);
    }

    fn sign(&mut self, centre: f64, top: f64) {
        let Ok(letters) = serde_json::from_str::<Vec<(usize, Vec<Vec<[f64; 2]>>)>>(SIGN) else {
            return;
        };
        let place = Face::placer(
            self.origin,
            self.along,
            self.out * (PANEL_DEPTH_M + 0.03),
            self.ground,
        );
        for (tint, shape) in letters {
            let rings: Vec<Vec<DVec2>> = shape
                .iter()
                .map(|ring| {
                    ring.iter()
                        .map(|at| DVec2::from_array(*at) / SIGN_UNIT + DVec2::new(centre, top))
                        .collect()
                })
                .collect();
            self.builder
                .polygon(&rings, &place, INKS[tint % INKS.len()], PLAIN);
        }
    }

    fn entrance(&mut self, width: f64, panels: [[f64; 2]; 2]) {
        let [left, right] = [panels[0][1], panels[1][0]];
        let ramp = [
            self.point(left, 0.62, 0.1),
            self.point(right, 0.62, 0.1),
            self.point(right, 0.42, 4.0),
            self.point(left, 0.42, 4.0),
        ];
        self.builder.quad(ramp, CONCRETE, GRAIN);
        for u in [left, right] {
            self.rail(u, [1.6, 1.35]);
        }
        let boxes = panels
            .iter()
            .flat_map(|[from, to]| {
                let count = ((to - from) / 0.78) as usize;
                (0..count).map(move |index| from + 0.45 + 0.78 * index as f64)
            })
            .chain([0.6, width - 0.6]);
        for u in boxes.collect::<Vec<_>>() {
            let depth = PANEL_DEPTH_M + 0.55;
            let base = |half: f64| {
                [[-half, -half], [half, -half], [half, half], [-half, half]]
                    .map(|[du, dd]| self.origin + self.along * (u + du) + self.out * (depth + dd))
            };
            let under = Point::new(self.origin, self.ground, 0.0);
            let (pot, leaves) = (base(0.3), base(0.24));
            self.builder.prism(&pot, under, [0.4, 1.05], WHITE, PLAIN);
            self.builder
                .prism(&leaves, under, [1.05, 1.42], LEAF, GRAIN);
        }
    }

    fn rail(&mut self, u: f64, [high, low]: [f64; 2]) {
        let ends = [self.point(u, high, 0.2), self.point(u, low, 4.0)];
        self.builder.beam(ends, 0.07, 0.06, STEEL, PLAIN);
        for step in 0..=4 {
            let share = f64::from(step) / 4.0;
            let top = high + (low - high) * share;
            let foot = self.point(u, 0.4, 0.2 + 3.8 * share);
            self.builder.beam(
                [foot, foot.moved(self.out * 0.05)],
                0.05,
                top - 0.4,
                STEEL,
                PLAIN,
            );
        }
    }

    fn side(&mut self, length: f64, eaves: f64, is_water_side: bool) {
        self.sheet(
            &[[0.0, 0.0], [length, 0.0], [length, eaves], [0.0, eaves]],
            0.06,
            BEIGE,
            WORN,
        );
        let bays = (length / PILLAR_SPACING_M).round().max(1.0);
        let bay = length / bays;
        for index in 0..bays as usize {
            let start = bay * index as f64;
            let [from, to] = [start + 0.5, start + bay - 0.5];
            if is_water_side {
                self.sheet(
                    &[[from, 0.5], [to, 0.5], [to, 3.8], [from, 3.8]],
                    0.1,
                    GLASS,
                    PLAIN,
                );
                for step in 1..5 {
                    let u = from + (to - from) * f64::from(step) / 5.0;
                    self.rod([u, 0.5], [u, 3.8], 0.035, 0.12, STEEL);
                }
                self.slab([from, to], [4.0, 4.35], 0.5, CONCRETE);
                self.slab([from + 0.3, to - 0.3], [5.6, eaves - 1.9], 0.18, WHITE);
            } else {
                for u in [from + 1.0, to - 2.2] {
                    self.sheet(
                        &[[u, 1.0], [u + 1.2, 1.0], [u + 1.2, 3.2], [u, 3.2]],
                        0.1,
                        GLASS,
                        PLAIN,
                    );
                }
            }
        }
        for index in 0..=bays as usize {
            let u = bay * index as f64;
            self.slab(
                [(u - 0.28).max(0.0), (u + 0.28).min(length)],
                [0.0, eaves],
                0.42,
                CONCRETE,
            );
        }
        self.slab([0.0, length], [eaves - 0.55, eaves], 0.3, BEIGE);
    }
}

pub(super) fn roof(
    builder: &mut Builder,
    hall: &Hall,
    corners: [DVec2; 4],
    ground: f64,
    [sheet, rib]: [Color; 2],
) {
    let [front_left, front_right, back_right, back_left] = corners;
    let eaves = hall.eaves_m + ROOF_PROUD_M;
    let ridge = [
        (front_left + front_right) / 2.0,
        (back_left + back_right) / 2.0,
    ];
    let out = (front_left + front_right - back_left - back_right).normalize_or_zero();
    let top = |at: DVec2| {
        Point::new(
            at + out * FRAME_DEPTH_M * end_of(at, ridge, out),
            ground,
            eaves + hall.rise_m,
        )
    };
    let low = |at: DVec2| {
        Point::new(
            at + out * FRAME_DEPTH_M * end_of(at, ridge, out),
            ground,
            eaves,
        )
    };
    let length = ridge[0].distance(ridge[1]);
    let count = (length / RIB_SPACING_M) as usize;
    for [front, back] in [[front_left, back_left], [front_right, back_right]] {
        builder.quad(
            [low(front), low(back), top(ridge[1]), top(ridge[0])],
            sheet,
            WORN,
        );
        for index in 0..=count {
            let share = index as f64 / count.max(1) as f64;
            let foot = low(front.lerp(back, share));
            let head = top(ridge[0].lerp(ridge[1], share));
            builder.beam([foot, head], 0.14, 0.07, rib, PLAIN);
        }
    }
    builder.beam([top(ridge[0]), top(ridge[1])], 0.5, 0.16, rib, PLAIN);
}

fn end_of(at: DVec2, ridge: [DVec2; 2], out: DVec2) -> f64 {
    if (at - ridge[1]).dot(out) > (ridge[0] - at).dot(out) {
        1.0
    } else {
        0.0
    }
}

fn vents(builder: &mut Builder, hall: &Hall, corners: [DVec2; 4], ground: f64) {
    let [front_left, front_right, back_right, back_left] = corners;
    for row in [0.66, 0.84] {
        for column in 0..5 {
            let share = 0.07 + 0.028 * f64::from(column);
            let start = front_left.lerp(back_left, share);
            let end = front_right.lerp(back_right, share);
            let at = start.lerp(end, row);
            let roof_height = hall.eaves_m + hall.rise_m * (2.0 * (1.0 - row));
            let ring = |radius: f64| super::builder::ring(at, radius, VENT_SIDES);
            let under = Point::new(at, ground, roof_height);
            builder.prism(&ring(0.42), under, [-0.3, 0.9], VENT, PLAIN);
            builder.prism(&ring(0.66), under, [0.9, 1.25], STEEL, PLAIN);
        }
    }
}

pub(super) fn face(builder: &mut Builder, [from, to]: [DVec2; 2], ground: f64) -> Face<'_> {
    let along = (to - from).normalize_or_zero();
    Face {
        builder,
        origin: from,
        along,
        out: -along.perp(),
        ground,
    }
}

pub fn build(builder: &mut Builder, site: &Site, halls: &[Hall]) {
    for hall in halls {
        let flat = site.flatten(&hall.corners);
        if hall.style == HallStyle::Tower {
            super::hall_tower::build(builder, site, hall);
            continue;
        }
        if hall.style == HallStyle::Port {
            super::hall_port::build(builder, site, hall);
            continue;
        }
        let [front_left, front_right, back_right, back_left] = [flat[0], flat[1], flat[2], flat[3]];
        let ground = site.ground((front_left + front_right) / 2.0);
        face(builder, [front_left, front_right], ground).front(
            front_left.distance(front_right),
            hall.eaves_m,
            hall.rise_m,
        );
        face(builder, [front_right, back_right], ground).side(
            front_right.distance(back_right),
            hall.eaves_m,
            true,
        );
        face(builder, [back_left, front_left], ground).side(
            back_left.distance(front_left),
            hall.eaves_m,
            false,
        );
        let outline = [front_left, front_right, back_right, back_left];
        roof(builder, hall, outline, ground, [ROOF, RIB]);
        vents(builder, hall, outline, ground);
    }
}
