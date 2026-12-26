use glam::{DVec2, DVec3};

use super::super::cut::{below, span};
use super::super::houses::{Covering, Finish, HousePlace, HouseType, Zone, draw, pick};
use super::super::{Building, FOUNDATION_M, StyleBook, SurfaceColor};
use super::{BuildingDetail, Corner, Look, MeshBuilder, SHORTEST_WALL_M, area, decimetres};

mod plinth;
mod yard;

const COLONIAL_CODE: u16 = 3;
const STOREY_M: f64 = 3.0;
const MOST_FLOORS: u32 = 4;
const LOWEST_EAVE_M: f64 = 2.4;
const FRONT_QUADRANT: f64 = 0.707;
const PARAPET_M: f64 = 0.45;
const COPING_M: f64 = 0.25;
const ON_THE_CUT_M: f64 = 0.02;
const SMALLEST_TANK_HOUSE_M2: f64 = 30.0;
const TANK_HALF_M: f64 = 0.6;
const TANK_HEIGHT_M: f64 = 1.1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Front,
    Side,
    Back,
    Blind,
    Shop,
    Plain,
    Gate,
    Roof,
}

#[derive(Clone, Copy)]
struct Slope {
    axis: DVec2,
    from: f64,
    base: f64,
    per_metre: f64,
}

impl Slope {
    fn at(&self, point: DVec2) -> f64 {
        self.base + (point.dot(self.axis) - self.from) * self.per_metre
    }
}

struct Piece {
    ring: Vec<DVec2>,
    slope: Slope,
    cut: Option<(DVec2, f64)>,
}

struct Panel {
    role: Role,
    finish: u16,
    color: SurfaceColor,
}

struct House<'a> {
    kind: &'a HouseType,
    marks: &'a [(DVec2, f64)],
    look: Look,
    seed: u32,
    floors: u32,
    front: DVec2,
    joined: u8,
    bottom: f64,
    foot: f64,
}

impl House<'_> {
    fn code(&self, role: Role, finish: u16) -> u16 {
        let floors = (self.floors - 1) as u16;
        4 | (role as u16) << 3 | finish << 6 | floors << 8 | ((self.seed >> 8) as u16 & 63) << 10
    }

    fn quadrant(&self, outward: DVec2) -> u8 {
        let ahead = outward.dot(self.front);
        if ahead >= FRONT_QUADRANT {
            0
        } else if ahead <= -FRONT_QUADRANT {
            2
        } else if outward.dot(self.front.perp()) > 0.0 {
            1
        } else {
            3
        }
    }

    fn ground_at(&self, point: DVec2) -> f64 {
        self.marks
            .iter()
            .min_by(|a, b| {
                a.0.distance_squared(point)
                    .total_cmp(&b.0.distance_squared(point))
            })
            .map_or(self.look.ground, |mark| mark.1)
    }

    fn is_joined(&self, quadrant: u8) -> bool {
        self.joined & (1 << quadrant) != 0
    }
}

pub(super) fn front_of(outline: &[DVec2], bearing: Option<u16>) -> DVec2 {
    if let Some(bearing) = bearing {
        let angle = f64::from(bearing).to_radians();
        return DVec2::new(angle.sin(), angle.cos());
    }
    (0..outline.len())
        .map(|index| outline[(index + 1) % outline.len()] - outline[index])
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .and_then(|along| (-along.perp()).try_normalize())
        .unwrap_or(DVec2::NEG_Y)
}

fn counterclockwise(outline: &[DVec2]) -> Vec<DVec2> {
    let twice: f64 = (0..outline.len())
        .map(|index| outline[index].perp_dot(outline[(index + 1) % outline.len()]))
        .sum();
    let mut ring = outline.to_vec();
    if twice < 0.0 {
        ring.reverse();
    }
    ring
}

fn pieces(
    body: &[DVec2],
    covering: Covering,
    front: DVec2,
    seed: u32,
    height: [f64; 2],
) -> Vec<Piece> {
    let [ground_eave, total] = height;
    let [across, along] = [front, front.perp()].map(|axis| span(body, axis));
    let flat = |base| {
        vec![Piece {
            ring: body.to_vec(),
            slope: Slope {
                axis: front,
                from: 0.0,
                base,
                per_metre: 0.0,
            },
            cut: None,
        }]
    };
    let rise = |width: f64| match covering {
        Covering::ClayGable => (width * 0.17).min(1.5),
        Covering::ClaySingle => (width * 0.12).min(1.1),
        Covering::FibreSingle => (width * 0.09).min(0.8),
        Covering::Slab => 0.0,
    };
    match covering {
        Covering::Slab => flat(total),
        Covering::ClaySingle | Covering::FibreSingle => {
            let width = (across[1] - across[0]).max(0.5);
            let rise = rise(width);
            vec![Piece {
                ring: body.to_vec(),
                slope: Slope {
                    axis: front,
                    from: across[0],
                    base: (total - rise).max(ground_eave),
                    per_metre: rise / width,
                },
                cut: None,
            }]
        }
        Covering::ClayGable => {
            let ridge_follows_street = (along[1] - along[0]) * 1.15 >= across[1] - across[0]
                || draw(seed, 11).is_multiple_of(3);
            let (axis, [low, high]) = if ridge_follows_street {
                (front, across)
            } else {
                (front.perp(), along)
            };
            let half = ((high - low) / 2.0).max(0.25);
            let middle = low + half;
            let rise = rise(high - low);
            let eave = (total - rise * 0.6).max(ground_eave);
            let found: Vec<Piece> = [(axis, low, middle), (-axis, -high, -middle)]
                .into_iter()
                .map(|(axis, from, limit)| Piece {
                    ring: below(body, axis, limit),
                    slope: Slope {
                        axis,
                        from,
                        base: eave,
                        per_metre: rise / half,
                    },
                    cut: Some((axis, limit)),
                })
                .filter(|piece| !piece.ring.is_empty())
                .collect();
            if found.is_empty() { flat(total) } else { found }
        }
    }
}

impl MeshBuilder {
    pub(super) fn add_house(
        &mut self,
        outline: &[DVec2],
        building: &Building,
        detail: BuildingDetail,
        styles: &StyleBook,
        ([bottom, ground, top], marks): ([f64; 3], &[(DVec2, f64)]),
        look: Look,
    ) {
        let outline = counterclockwise(outline);
        let book = styles.houses();
        let height = top - ground;
        let floors = building
            .floors
            .filter(|floors| *floors > 0)
            .unwrap_or_else(|| (height / STOREY_M).round().max(1.0) as u32)
            .min(MOST_FLOORS);
        let seed = building.block.unwrap_or(look.facade.seed);
        let zone = if building.old_town {
            Zone::OldTown
        } else if building.block.is_some() {
            Zone::Estate
        } else {
            Zone::Any
        };
        let place = HousePlace {
            area_m2: area(&outline),
            floors,
            crowding: building.crowding,
            main_street: building.main_street,
            zone,
        };
        let house = House {
            kind: book.choose(&place, seed),
            marks,
            look,
            seed,
            floors,
            front: front_of(&outline, building.front),
            joined: building.joined,
            bottom,
            foot: marks.iter().map(|mark| mark.1).fold(ground, f64::min) - FOUNDATION_M,
        };
        let yard = (detail.has_yards && !detail.is_solid && house.kind.yard)
            .then(|| yard::split(&outline, house.front, house.is_joined(0)))
            .flatten();
        let body = yard.as_ref().map_or(outline.as_slice(), |yard| &yard.body);
        let eave_floor = ground + LOWEST_EAVE_M * f64::from(floors);
        let eave_floor = eave_floor.min(top);
        let roof = pieces(body, house.kind.roof, house.front, seed, [eave_floor, top]);
        let paint = |finish: Finish| match (finish, building.facade) {
            (Finish::Paint, Some(color)) => color,
            _ => book.wall(finish, seed),
        };
        let front = Panel {
            role: if house.kind.shop {
                Role::Shop
            } else {
                Role::Front
            },
            finish: (house.kind.front as u16).min(COLONIAL_CODE),
            color: paint(house.kind.front),
        };
        let other = Panel {
            role: Role::Side,
            finish: house.kind.sides as u16,
            color: paint(house.kind.sides),
        };
        let covering = building
            .roof
            .unwrap_or_else(|| book.covering(house.kind.roof, seed));
        for piece in &roof {
            self.add_house_walls(&house, piece, &roof, [&front, &other]);
            self.add_slope(&house, piece, covering);
        }
        if house.bottom >= ground {
            self.add_house_plinth(&house, body, &other);
        }
        if !detail.has_yards {
            return;
        }
        if let Some(yard) = &yard {
            let gate = pick(&book.gates, seed, 12);
            self.add_yard(&house, yard, [front.color, gate]);
            if house.kind.porch {
                self.add_porch(&house, yard, ground, covering);
            }
            if house.kind.stairs && floors > 1 {
                self.add_stairs(&house, yard, ground, other.color);
            }
        }
        let has_tank = place.area_m2 >= SMALLEST_TANK_HOUSE_M2
            && f64::from(draw(seed, 13) % 1000) < house.kind.tank * 1000.0;
        if has_tank {
            let centre = body.iter().sum::<DVec2>() / body.len() as f64;
            let [back, ahead] = span(body, house.front);
            let at = centre - house.front * (ahead - back) * 0.2;
            let base = roof
                .iter()
                .map(|piece| piece.slope.at(at))
                .fold(f64::INFINITY, f64::min);
            self.add_tank(&house, at, base, pick(&book.tanks, seed, 14));
        }
    }

    fn add_house_walls(
        &mut self,
        house: &House,
        piece: &Piece,
        roof: &[Piece],
        [front, other]: [&Panel; 2],
    ) {
        let highest = roof
            .iter()
            .flat_map(|piece| piece.ring.iter().map(|point| piece.slope.at(*point)))
            .fold(f64::NEG_INFINITY, f64::max);
        for (index, start) in piece.ring.iter().enumerate() {
            let end = piece.ring[(index + 1) % piece.ring.len()];
            let along = end - *start;
            if along.length() < SHORTEST_WALL_M {
                continue;
            }
            let is_cut = piece.cut.is_some_and(|(axis, limit)| {
                [*start, end]
                    .iter()
                    .all(|point| (point.dot(axis) - limit).abs() < ON_THE_CUT_M)
            });
            if is_cut {
                continue;
            }
            let outward = DVec2::new(along.y, -along.x).normalize();
            let quadrant = house.quadrant(outward);
            let tops = [*start, end].map(|point| piece.slope.at(point));
            let is_flat_roof = house.kind.roof == Covering::Slab;
            if quadrant == 0 {
                let rises = house.kind.parapet || is_flat_roof;
                let wall_top = if house.kind.parapet {
                    highest + PARAPET_M
                } else if is_flat_roof {
                    highest + COPING_M
                } else {
                    f64::NAN
                };
                let at_top = if rises { [wall_top; 2] } else { tops };
                self.add_panel(house, [*start, end], house.bottom, at_top, outward, front);
                if rises {
                    let back = Panel {
                        role: Role::Plain,
                        finish: other.finish,
                        color: other.color,
                    };
                    let lowest = tops[0].min(tops[1]);
                    self.add_panel(house, [end, *start], lowest, at_top, -outward, &back);
                }
                continue;
            }
            let role = if house.is_joined(quadrant) {
                Role::Blind
            } else if quadrant == 2 {
                Role::Back
            } else {
                Role::Side
            };
            let panel = Panel {
                role,
                finish: other.finish,
                color: other.color,
            };
            let coping = if is_flat_roof { COPING_M } else { 0.0 };
            let tops = tops.map(|top| top + coping);
            self.add_panel(house, [*start, end], house.bottom, tops, outward, &panel);
        }
    }

    fn add_panel(
        &mut self,
        house: &House,
        [start, end]: [DVec2; 2],
        bottom: f64,
        [first_top, last_top]: [f64; 2],
        outward: DVec2,
        panel: &Panel,
    ) {
        let first = self.corners.len() as u32;
        let length = decimetres(start.distance(end));
        let street = match panel.role {
            Role::Plain | Role::Gate => (house.ground_at(start) + house.ground_at(end)) / 2.0,
            _ => house.look.ground,
        };
        let height = decimetres(first_top.min(last_top) - street);
        let code = house.code(panel.role, panel.finish);
        for (point, along, level) in [
            (start, 0, bottom),
            (end, length, bottom),
            (end, length, last_top),
            (start, 0, first_top),
        ] {
            self.corners.push(Corner {
                position: point.extend(level),
                above_ground: level - street,
                normal: outward.extend(0.0),
                has_known_height: house.look.has_known_height,
                color: Some(panel.color),
                facade: [along, length, height, code],
            });
        }
        self.indices
            .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
    }

    fn add_slope(&mut self, house: &House, piece: &Piece, color: SurfaceColor) {
        let points: Vec<[f64; 2]> = piece.ring.iter().map(|point| point.to_array()).collect();
        let mut triangles: Vec<u32> = Vec::new();
        self.earcut.earcut_slice(&points, &[], &mut triangles);
        let slope = piece.slope;
        let normal = (-slope.axis * slope.per_metre).extend(1.0).normalize();
        let across = slope.axis.perp();
        let [low, _] = span(&piece.ring, across);
        let finish = match house.kind.roof {
            Covering::ClayGable | Covering::ClaySingle => 0,
            Covering::FibreSingle => 1,
            Covering::Slab => 2,
        };
        let code = house.code(Role::Roof, finish);
        let first = self.corners.len() as u32;
        for [a, b, c] in triangles.as_chunks::<3>().0 {
            let [start, middle, end] =
                [a, b, c].map(|index| DVec2::from_array(points[*index as usize]));
            let is_counterclockwise = (middle - start).perp_dot(end - start) > 0.0;
            let (b, c) = if is_counterclockwise { (b, c) } else { (c, b) };
            self.indices.extend([a, b, c].map(|index| first + index));
        }
        for point in &piece.ring {
            let level = slope.at(*point);
            self.corners.push(Corner {
                position: point.extend(level),
                above_ground: level - house.look.ground,
                normal,
                has_known_height: house.look.has_known_height,
                color: Some(color),
                facade: [decimetres(point.dot(across) - low), 0, 0, code],
            });
        }
    }

    fn add_tank(&mut self, house: &House, at: DVec2, base: f64, color: SurfaceColor) {
        let [ahead, aside] = [house.front, house.front.perp()].map(|axis| axis * TANK_HALF_M);
        let ring = [
            at + ahead - aside,
            at + ahead + aside,
            at - ahead + aside,
            at - ahead - aside,
        ];
        let panel = Panel {
            role: Role::Plain,
            finish: Finish::Paint as u16,
            color,
        };
        let top = base + TANK_HEIGHT_M;
        for index in 0..4 {
            let [start, end] = [ring[index], ring[(index + 1) % 4]];
            let along = end - start;
            let outward = DVec2::new(along.y, -along.x).normalize_or_zero();
            self.add_panel(house, [start, end], base - 0.1, [top; 2], outward, &panel);
        }
        let lid = ring.map(|point| point.extend(top));
        self.add_plate(house, &lid, DVec3::Z, color);
    }

    fn add_plate(&mut self, house: &House, points: &[DVec3], outward: DVec3, color: SurfaceColor) {
        let code = house.code(Role::Plain, Finish::Paint as u16);
        let look = house.look.painted(color);
        let inside = points.iter().sum::<DVec3>() / points.len() as f64 - outward;
        self.add_polygon(points, inside, outward, look, [0, 0, 0, code]);
    }
}

#[cfg(test)]
mod tests;
