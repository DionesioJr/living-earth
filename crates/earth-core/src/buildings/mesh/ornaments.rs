use glam::{DVec2, DVec3};

use super::super::notes::{Clock, Design, Pediment};
use super::super::runs::{Run, difference};
use super::super::style::Balcony;
use super::super::{FacadeStyle, SurfaceColor};
use super::{Look, MeshBuilder};

const CORNICE_DEPTH_M: f64 = 0.28;
const CORNICE_THICKNESS_M: f64 = 0.3;
const CROWN_DEPTH_M: f64 = 0.45;
const CROWN_THICKNESS_M: f64 = 0.45;
const SLAB_DEPTH_M: f64 = 0.6;
const SLAB_THICKNESS_M: f64 = 0.16;
const RAIL_HEIGHT_M: f64 = 1.0;
const RAIL_STEP_M: f64 = 0.28;
const BALUSTER_STEP_M: f64 = 0.36;
const MERLON_STEP_M: f64 = 1.3;
const CLOCK_SIDES: u32 = 16;
const CURVE_STEPS: u32 = 8;
const WIDEST_MITRE: f64 = 2.0;
const CLOCK_DEPTH_M: f64 = 0.06;

#[derive(Clone, Copy)]
pub(super) struct Stand {
    pub origin: DVec2,
    pub along: DVec2,
    pub out: DVec2,
}

impl Stand {
    pub(super) fn point(&self, u: f64, n: f64, z: f64) -> DVec3 {
        (self.origin + self.along * u + self.out * n).extend(z)
    }
}

impl MeshBuilder {
    pub(super) fn add_quad(&mut self, points: [DVec3; 4], outward: DVec3, look: Look) {
        let inside = points.iter().sum::<DVec3>() / 4.0 - outward;
        self.add_flat(&points, inside, outward, look);
    }

    pub(super) fn add_box(
        &mut self,
        stand: Stand,
        u: [f64; 2],
        n: [f64; 2],
        z: [f64; 2],
        look: Look,
    ) {
        let corner = |i: usize, j: usize, k: usize| stand.point(u[i], n[j], z[k]);
        let out = stand.out.extend(0.0);
        let along = stand.along.extend(0.0);
        let faces = [
            (
                [
                    corner(0, 1, 0),
                    corner(1, 1, 0),
                    corner(1, 1, 1),
                    corner(0, 1, 1),
                ],
                out,
            ),
            (
                [
                    corner(0, 0, 1),
                    corner(0, 1, 1),
                    corner(1, 1, 1),
                    corner(1, 0, 1),
                ],
                DVec3::Z,
            ),
            (
                [
                    corner(0, 0, 0),
                    corner(0, 1, 0),
                    corner(1, 1, 0),
                    corner(1, 0, 0),
                ],
                -DVec3::Z,
            ),
            (
                [
                    corner(0, 0, 0),
                    corner(0, 1, 0),
                    corner(0, 1, 1),
                    corner(0, 0, 1),
                ],
                -along,
            ),
            (
                [
                    corner(1, 0, 0),
                    corner(1, 1, 0),
                    corner(1, 1, 1),
                    corner(1, 0, 1),
                ],
                along,
            ),
        ];
        for (points, outward) in faces {
            self.add_quad(points, outward, look);
        }
    }

    pub(super) fn add_cornice(
        &mut self,
        ring: &[DVec2],
        level: f64,
        depth: f64,
        thickness: f64,
        look: Look,
    ) {
        let count = ring.len();
        let outward = |from: DVec2, to: DVec2| -(to - from).normalize_or_zero().perp();
        let outer: Vec<DVec2> = (0..count)
            .map(|index| {
                let point = ring[index];
                let before = outward(ring[(index + count - 1) % count], point);
                let after = outward(point, ring[(index + 1) % count]);
                let spread = (1.0 + before.dot(after)).max(2.0 / (WIDEST_MITRE * WIDEST_MITRE));
                point + (before + after) * (depth / spread)
            })
            .collect();
        for index in 0..count {
            let next = (index + 1) % count;
            let [a, b, c, d] = [ring[index], ring[next], outer[next], outer[index]];
            let out = outward(a, b).extend(0.0);
            let low = level - thickness;
            self.add_quad(
                [
                    d.extend(low),
                    c.extend(low),
                    c.extend(level),
                    d.extend(level),
                ],
                out,
                look,
            );
            self.add_quad(
                [
                    a.extend(level),
                    b.extend(level),
                    c.extend(level),
                    d.extend(level),
                ],
                DVec3::Z,
                look,
            );
            self.add_quad(
                [a.extend(low), b.extend(low), c.extend(low), d.extend(low)],
                -DVec3::Z,
                look,
            );
        }
    }

    pub(super) fn add_cornices(
        &mut self,
        ring: &[DVec2],
        style: &FacadeStyle,
        [ground, top]: [f64; 2],
        look: Look,
    ) {
        if !style.cornices {
            return;
        }
        let trim = look.painted(style.trim);
        self.add_cornice(
            ring,
            top - style.parapet_m,
            CROWN_DEPTH_M,
            CROWN_THICKNESS_M,
            trim,
        );
        if style.parapet_m > 0.3 {
            self.add_cornice(ring, top + 0.05, 0.14, 0.18, trim);
        }
        let stretch = style.stretch(top - ground);
        let mut level = ground;
        for floor in &style.floors[..style.floors.len() - 1] {
            level += floor.height_m * stretch;
            self.add_cornice(ring, level, CORNICE_DEPTH_M, CORNICE_THICKNESS_M, trim);
        }
    }

    pub(super) fn add_balconies(
        &mut self,
        run: &Run,
        style: &FacadeStyle,
        [ground, top]: [f64; 2],
        look: Look,
    ) {
        let stretch = style.stretch(top - ground);
        let (count, cell) = style.bays(run.length_m);
        let mut level = ground;
        for floor in &style.floors {
            let base = level;
            level += floor.height_m * stretch;
            let slab = look.painted(style.trim);
            let rail = look.painted(style.rail);
            let is_stone = style.balustrade;
            match floor.balcony {
                Balcony::None => {}
                Balcony::Continuous => {
                    for edge in &run.edges {
                        let stand = Stand {
                            origin: edge.start,
                            along: edge.direction(),
                            out: edge.outward(),
                        };
                        self.add_balcony(
                            stand,
                            [0.05, edge.length() - 0.05],
                            base,
                            slab,
                            rail,
                            is_stone,
                        );
                    }
                }
                Balcony::Each => {
                    let width = (floor.width_m + 0.5).min(cell - 0.15);
                    for bay in 0..count {
                        let Some((edge, _)) = run.at((f64::from(bay) + 0.5) * cell) else {
                            continue;
                        };
                        let middle = (f64::from(bay) + 0.5) * cell - edge.along_m;
                        let low = (middle - width / 2.0).max(0.0);
                        let high = (middle + width / 2.0).min(edge.length());
                        let stand = Stand {
                            origin: edge.start,
                            along: edge.direction(),
                            out: edge.outward(),
                        };
                        self.add_balcony(stand, [low, high], base, slab, rail, is_stone);
                    }
                }
            }
        }
    }

    fn add_balcony(
        &mut self,
        stand: Stand,
        [low, high]: [f64; 2],
        level: f64,
        slab: Look,
        rail: Look,
        is_stone: bool,
    ) {
        if high - low < 0.5 {
            return;
        }
        self.add_box(
            stand,
            [low, high],
            [0.0, SLAB_DEPTH_M],
            [level - SLAB_THICKNESS_M, level],
            slab,
        );
        let metal = if is_stone { slab } else { rail };
        let front = SLAB_DEPTH_M - 0.04;
        self.add_box(
            stand,
            [low, high],
            [front - 0.08, front + 0.02],
            [level + RAIL_HEIGHT_M - 0.09, level + RAIL_HEIGHT_M],
            metal,
        );
        let [step, width] = if is_stone {
            [BALUSTER_STEP_M, 0.14]
        } else {
            [RAIL_STEP_M, 0.04]
        };
        let posts = ((high - low) / step).floor().max(1.0);
        let gap = (high - low - width) / posts;
        for post in 0..=posts as u32 {
            let u = low + f64::from(post) * gap;
            self.add_quad(
                [
                    stand.point(u, front, level),
                    stand.point(u + width, front, level),
                    stand.point(u + width, front, level + RAIL_HEIGHT_M - 0.09),
                    stand.point(u, front, level + RAIL_HEIGHT_M - 0.09),
                ],
                stand.out.extend(0.0),
                metal,
            );
        }
    }

    pub(super) fn add_crowning(
        &mut self,
        runs: &[Run],
        design: &Design,
        style: &FacadeStyle,
        [ground, top]: [f64; 2],
        look: Look,
    ) {
        if design.has_merlons {
            let stone = look.painted(style.trim);
            for edge in runs.iter().flat_map(|run| &run.edges) {
                let stand = Stand {
                    origin: edge.start,
                    along: edge.direction(),
                    out: edge.outward(),
                };
                let count = (edge.length() / MERLON_STEP_M).floor() as u32;
                for merlon in 0..count {
                    let u = f64::from(merlon) * edge.length() / f64::from(count) + 0.15;
                    self.add_box(stand, [u, u + 0.6], [-0.3, 0.1], [top, top + 0.7], stone);
                }
            }
        }
        for pediment in &design.pediments {
            if let Some(stand) = facing(runs, pediment.toward) {
                self.add_pediment(stand, pediment, top, style, look);
            }
        }
        for clock in &design.clocks {
            if let Some(stand) = facing(runs, clock.toward) {
                self.add_clock(stand, clock, ground + clock.height_m, style, look);
            }
        }
    }

    fn add_pediment(
        &mut self,
        stand: Stand,
        pediment: &Pediment,
        base: f64,
        style: &FacadeStyle,
        look: Look,
    ) {
        let half = pediment.width_m / 2.0;
        let outline: Vec<[f64; 2]> = if pediment.is_curved {
            (0..=CURVE_STEPS)
                .map(|step| {
                    let angle =
                        std::f64::consts::PI * (1.0 - f64::from(step) / f64::from(CURVE_STEPS));
                    [half * angle.cos(), pediment.rise_m * angle.sin()]
                })
                .collect()
        } else {
            vec![[-half, 0.0], [0.0, pediment.rise_m], [half, 0.0]]
        };
        let wall = look.painted(style.wall);
        let trim = look.painted(style.trim);
        let out = stand.out.extend(0.0);
        let front: Vec<DVec3> = outline
            .iter()
            .map(|[u, z]| stand.point(*u, 0.12, base + z))
            .collect();
        self.add_flat(&front, stand.point(0.0, -1.0, base), out, wall);
        for pair in outline.windows(2) {
            let [[a, low], [b, high]] = [pair[0], pair[1]];
            let edge = |u: f64, z: f64, n: f64| stand.point(u, n, base + z);
            let up = (stand.along * (low - high))
                .extend(b - a)
                .normalize_or_zero();
            self.add_quad(
                [
                    edge(a, low, -0.25),
                    edge(b, high, -0.25),
                    edge(b, high, 0.3),
                    edge(a, low, 0.3),
                ],
                up,
                trim,
            );
            self.add_quad(
                [
                    edge(a, low - 0.25, 0.3),
                    edge(b, high - 0.25, 0.3),
                    edge(b, high, 0.3),
                    edge(a, low, 0.3),
                ],
                out,
                trim,
            );
        }
        if pediment.finial_m > 0.0 {
            let crest = base + pediment.rise_m;
            self.add_box(stand, [-0.3, 0.3], [-0.2, 0.2], [crest, crest + 0.4], trim);
            self.add_box(
                stand,
                [-0.16, 0.16],
                [-0.12, 0.12],
                [crest + 0.4, crest + pediment.finial_m],
                look.painted(style.plinth),
            );
        }
    }

    fn add_clock(
        &mut self,
        stand: Stand,
        clock: &Clock,
        height: f64,
        style: &FacadeStyle,
        look: Look,
    ) {
        let out = stand.out.extend(0.0);
        let mut disc = |radius: f64, depth: f64, color: SurfaceColor| {
            let points: Vec<DVec3> = (0..CLOCK_SIDES)
                .map(|side| {
                    let turn = DVec2::from_angle(
                        f64::from(side) / f64::from(CLOCK_SIDES) * std::f64::consts::TAU,
                    ) * radius;
                    stand.point(turn.x, depth, height + turn.y)
                })
                .collect();
            self.add_flat(
                &points,
                stand.point(0.0, -1.0, height),
                out,
                look.painted(color),
            );
        };
        disc(clock.radius_m * 1.2, CLOCK_DEPTH_M, style.plinth);
        disc(
            clock.radius_m,
            CLOCK_DEPTH_M * 1.6,
            SurfaceColor([238, 236, 228]),
        );
        let hand = look.painted(SurfaceColor([30, 30, 34]));
        for [width, rise] in [[0.08, clock.radius_m * 0.8], [clock.radius_m * 0.55, 0.08]] {
            self.add_quad(
                [
                    stand.point(-0.04, CLOCK_DEPTH_M * 2.2, height - 0.04),
                    stand.point(width - 0.04, CLOCK_DEPTH_M * 2.2, height - 0.04),
                    stand.point(width - 0.04, CLOCK_DEPTH_M * 2.2, height + rise),
                    stand.point(-0.04, CLOCK_DEPTH_M * 2.2, height + rise),
                ],
                out,
                hand,
            );
        }
    }
}

fn facing(runs: &[Run], toward: f64) -> Option<Stand> {
    let score = |run: &Run| run.length_m - difference(run.bearing(), toward) * 0.5;
    let run = runs
        .iter()
        .filter(|run| difference(run.bearing(), toward) < 60.0)
        .max_by(|a, b| score(a).total_cmp(&score(b)))?;
    let (edge, point) = run.at(run.length_m / 2.0)?;
    Some(Stand {
        origin: point,
        along: edge.direction(),
        out: edge.outward(),
    })
}
