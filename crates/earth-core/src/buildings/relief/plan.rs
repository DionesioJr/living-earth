use super::super::{FacadeKind, StyleBook};
use super::walls::{ReliefWall, chance};
use super::{described, houses, towers};

pub(super) const PAINTED: u8 = 2;
pub(super) const TRIM: u8 = 4;
pub(super) const STONE: u8 = 5;
pub(super) const WOOD: u8 = 6;
pub(super) const METAL: u8 = 7;
pub(super) const RAIL_GLASS: u8 = 8;
pub(super) const PORCH: u8 = 9;
pub(super) const BARS: u8 = 10;
pub(super) const GLASS: u8 = 11;
pub(super) const JOINERY: u8 = 12;
pub(super) const AIR_UNIT: u8 = 13;
pub(super) const FOLIAGE: u8 = 14;
pub(super) const CLOTH: u8 = 15;
pub(super) const LAMP: u8 = 16;
pub(super) const MEMBRANE: u8 = 17;
pub(super) const SOLAR: u8 = 18;
pub(super) const SMOOTH: u8 = 19;
pub(super) const TILES: u8 = 20;

pub(super) fn linear(channels: [u8; 3]) -> [f32; 3] {
    channels.map(|channel| {
        let value = f32::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    })
}

#[derive(Clone, Copy)]
pub(super) enum Paint {
    Linear([f32; 3]),
    Wall(f32),
}

impl Paint {
    pub(super) fn scaled(self, share: f32) -> Self {
        match self {
            Self::Linear(color) => Self::Linear(
                color.map(|channel| (channel * share + 0.012 * (share - 1.0).max(0.0)).min(1.0)),
            ),
            Self::Wall(wall) => Self::Wall((wall * share).min(1.0)),
        }
    }
}

pub(super) const WHITE: Paint = Paint::Linear([0.78, 0.77, 0.72]);
pub(super) const DARK: Paint = Paint::Linear([0.05, 0.05, 0.055]);
pub(super) const TIMBER: Paint = Paint::Linear([0.16, 0.075, 0.03]);
pub(super) const CONCRETE: Paint = Paint::Linear([0.46, 0.45, 0.42]);
pub(super) const ALUMINIUM: Paint = Paint::Linear([0.55, 0.57, 0.58]);

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Head {
    Flat,
    Round,
    Segment,
}

#[derive(Clone, Copy)]
pub(super) struct Opening {
    pub u: [f32; 2],
    pub v: [f32; 2],
    pub depth: f32,
    pub head: Head,
    pub back: u8,
    pub paint: Paint,
    pub reveal: Paint,
}

impl Opening {
    pub(super) fn new(u: [f32; 2], v: [f32; 2], depth: f32) -> Self {
        Self {
            u,
            v,
            depth,
            head: Head::Flat,
            back: PAINTED,
            paint: Paint::Wall(1.0),
            reveal: Paint::Wall(0.92),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Solid {
    pub u: [f32; 2],
    pub v: [f32; 2],
    pub out: [f32; 2],
    pub element: u8,
    pub paint: Paint,
    pub casts: bool,
    pub hole: Option<[f32; 4]>,
}

#[derive(Default)]
pub(super) struct Plan {
    pub openings: Vec<Opening>,
    pub solids: Vec<Solid>,
    pub is_close: bool,
    area: [f32; 4],
}

impl Plan {
    pub(super) fn clear(&mut self) {
        self.openings.clear();
        self.solids.clear();
    }

    pub(super) fn open(&mut self, opening: Opening) -> bool {
        let [left, right, bottom, top] = self.area;
        let fits = opening.u[0] >= left + 0.02
            && opening.u[1] <= right - 0.02
            && opening.v[0] >= bottom
            && opening.v[1] <= top - 0.03
            && opening.u[1] - opening.u[0] > 0.2
            && opening.v[1] - opening.v[0] > 0.2;
        let overlaps = self.openings.iter().any(|other| {
            opening.u[0] < other.u[1]
                && other.u[0] < opening.u[1]
                && opening.v[0] < other.v[1]
                && other.v[0] < opening.v[1]
        });
        if fits && !overlaps {
            self.openings.push(opening);
        }
        fits && !overlaps
    }

    pub(super) fn solid(&mut self, solid: Solid) {
        let [left, right, ..] = self.area;
        let u = [solid.u[0].max(left), solid.u[1].min(right)];
        if u[1] - u[0] > 0.004 && solid.v[1] - solid.v[0] > 0.004 {
            self.solids.push(Solid { u, ..solid });
        }
    }

    pub(super) fn band(&mut self, v: [f32; 2], depth: f32, element: u8, paint: Paint) {
        let [left, right, ..] = self.area;
        self.solid(Solid {
            u: [left, right],
            v,
            out: [0.0, depth],
            element,
            paint,
            casts: true,
            hole: None,
        });
    }

    pub(super) fn ledge(&mut self, u: [f32; 2], v: [f32; 2], out: f32, paint: Paint) {
        self.solid(Solid {
            u,
            v,
            out: [0.0, out],
            element: STONE,
            paint,
            casts: true,
            hole: None,
        });
    }

    pub(super) fn inside(
        &mut self,
        opening: &Opening,
        u: [f32; 2],
        v: [f32; 2],
        element: u8,
        paint: Paint,
    ) {
        self.solid(Solid {
            u,
            v,
            out: [-opening.depth, -opening.depth + 0.045],
            element,
            paint,
            casts: false,
            hole: Some([opening.u[0], opening.u[1], opening.v[0], opening.v[1]]),
        });
    }

    pub(super) fn frame(&mut self, opening: &Opening, width: f32, paint: Paint) {
        let ([u0, u1], [v0, v1]) = (opening.u, opening.v);
        self.inside(opening, [u0, u1], [v0, v0 + width], TRIM, paint);
        self.inside(opening, [u0, u1], [v1 - width, v1], TRIM, paint);
        self.inside(
            opening,
            [u0, u0 + width],
            [v0 + width, v1 - width],
            TRIM,
            paint,
        );
        self.inside(
            opening,
            [u1 - width, u1],
            [v0 + width, v1 - width],
            TRIM,
            paint,
        );
    }

    pub(super) fn mullion(&mut self, opening: &Opening, at: f32, width: f32, paint: Paint) {
        let v = opening.v;
        self.inside(
            opening,
            [at - width / 2.0, at + width / 2.0],
            v,
            TRIM,
            paint,
        );
    }

    pub(super) fn leaves(&mut self, opening: &Opening, top: f32, is_slatted: bool, paint: Paint) {
        let ([u0, u1], [v0, _]) = (opening.u, opening.v);
        let middle = (u0 + u1) / 2.0;
        let raised = |u: [f32; 2], v: [f32; 2], stands: f32| Solid {
            u,
            v,
            out: [-opening.depth, -opening.depth + stands],
            element: WOOD,
            paint,
            casts: false,
            hole: Some([opening.u[0], opening.u[1], opening.v[0], opening.v[1]]),
        };
        self.solid(raised([middle - 0.02, middle + 0.02], [v0, top], 0.04));
        let lighter = paint.scaled(1.45);
        for [left, right] in [[u0, middle], [middle, u1]] {
            let u = [left + 0.09, right - 0.09];
            if is_slatted {
                let mut at = v0 + 0.12;
                while at + 0.07 < top - 0.08 {
                    self.solid(Solid {
                        paint: lighter,
                        ..raised(u, [at, at + 0.065], 0.03)
                    });
                    at += 0.12;
                }
                continue;
            }
            for [low, high] in [[0.08, 0.34], [0.4, 0.94]] {
                let height = top - v0;
                let v = [v0 + height * low, v0 + height * high];
                self.solid(Solid {
                    paint: paint.scaled(0.4),
                    ..raised(u, v, 0.012)
                });
                self.solid(Solid {
                    paint: lighter,
                    ..raised(
                        [u[0] + 0.035, u[1] - 0.035],
                        [v[0] + 0.035, v[1] - 0.035],
                        0.04,
                    )
                });
            }
        }
    }

    pub(super) fn dress(&mut self, opening: &Opening, key: u32, shutter: Paint) {
        let ([u0, u1], [v0, v1]) = (opening.u, opening.v);
        let height = v1 - v0;
        let draw = chance(key, 201);
        if draw < 0.3 {
            let drop = height * (0.15 + 0.7 * chance(key, 202));
            self.solid(Solid {
                u: [u0 - 0.02, u1 + 0.02],
                v: [v1 - 0.16, v1 + 0.02],
                out: [-opening.depth * 0.5, 0.05],
                element: TRIM,
                paint: shutter,
                casts: true,
                hole: None,
            });
            let mut top = v1 - 0.16;
            while top > v1 - drop {
                self.solid(Solid {
                    u: [u0, u1],
                    v: [top - 0.085, top - 0.008],
                    out: [-opening.depth * 0.5, -opening.depth * 0.5 + 0.02],
                    element: METAL,
                    paint: shutter,
                    casts: false,
                    hole: Some([u0, u1, v0, v1]),
                });
                top -= 0.09;
            }
        }
    }

    pub(super) fn louvre(&mut self, opening: &Opening, left: f32, width: f32, paint: Paint) {
        let v = [opening.v[0] + 0.02, opening.v[1] - 0.02];
        let mut at = left;
        while at + 0.05 <= left + width {
            self.solid(Solid {
                u: [at, at + 0.055],
                v,
                out: [-0.06, 0.01],
                element: WOOD,
                paint,
                casts: false,
                hole: Some([opening.u[0], opening.u[1], opening.v[0], opening.v[1]]),
            });
            at += 0.11;
        }
    }
}

pub(super) fn bays(length: f32, target: f32) -> f32 {
    length / (length / target + 0.5).floor().max(1.0)
}

pub(super) fn lay_out(plan: &mut Plan, wall: &ReliefWall, styles: &StyleBook) {
    let top = wall.tops[0].min(wall.tops[1]);
    plan.area = [wall.span[0], wall.span[1], wall.bottom, top];
    if wall.is_gable {
        return;
    }
    if wall.kind() == FacadeKind::House as u32 {
        houses::lay_out(plan, wall);
    } else if wall.length_m() >= 1.5 {
        if wall.kind() == FacadeKind::Described as u32 {
            described::lay_out(plan, wall, styles);
        } else {
            towers::lay_out(plan, wall);
        }
    }
    drainpipe(plan, wall);
}

fn drainpipe(plan: &mut Plan, wall: &ReliefWall) {
    let length = wall.length_m();
    let top = wall.tops[0].min(wall.tops[1]);
    let is_end = wall.span[0] < 0.01;
    if length < 4.0 || !is_end || top < 2.5 || chance(wall.id, 203) < 0.55 {
        return;
    }
    let pipe = [0.05, 0.14];
    let is_free = plan
        .openings
        .iter()
        .all(|opening| opening.u[0] > pipe[1] + 0.02);
    if !is_free {
        return;
    }
    for (u, v, out) in [
        (pipe, [0.0, top - 0.05], [0.03, 0.12]),
        ([0.03, 0.16], [top - 0.2, top - 0.05], [0.0, 0.16]),
        ([0.03, 0.16], [0.9, 0.96], [0.0, 0.13]),
    ] {
        plan.solid(Solid {
            u,
            v,
            out,
            element: METAL,
            paint: ALUMINIUM,
            casts: true,
            hole: None,
        });
    }
}
