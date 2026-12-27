use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use earcut::Earcut;
use glam::{DVec2, DVec3};

use super::notes::{Design, RoofKind};
use super::outline::{enclosing_rectangle, simplified};
use super::roofs::{self, CLAY, RoofShape, SLATE};
use super::runs::{Run, difference, runs};
use super::{
    Building, FOUNDATION_M, Facade, FacadeKind, StyleBook, SurfaceColor, UNKNOWN_HEIGHT_M,
};
use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;
use crate::vector_tiles::LongitudeLatitude;

const SHORTEST_WALL_M: f64 = 0.01;
const OVERLAP_STEP_M: f64 = 0.012;
const LOWEST_HOUSE_M: f64 = 2.4;
const SMALLEST_HOUSE_M2: f64 = 15.0;
pub(super) const WITHOUT_RELIEF: i8 = -i8::MAX;

mod code;
mod cornice;
mod domes;
mod emit;
mod footing;
mod house;
mod lot;
mod measure;
mod neighbours;
mod ornaments;
mod roofing;
mod towers;

use measure::{area, decimetres, spread};
use neighbours::Neighbours;

use lot::Frontage;

pub use footing::Stance;

#[derive(Clone, Copy, Debug)]
pub struct BuildingDetail {
    pub smallest_box_m: f64,
    pub smallest_outline_m: f64,
    pub has_ornaments: bool,
    pub has_yards: bool,
    pub has_far_walls: bool,
    pub is_solid: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct BuildingVertex {
    pub position: [i16; 3],
    pub above_ground: i16,
    pub normal: [i8; 3],
    pub has_known_height: i8,
    pub color: [u8; 4],
    pub facade: [u16; 4],
}

pub struct BuildingMesh {
    pub center: DVec3,
    pub axes: [DVec3; 3],
    pub reach: DVec3,
    pub vertices: Vec<BuildingVertex>,
    pub indices: Vec<u32>,
}

struct Corner {
    position: DVec3,
    above_ground: f64,
    normal: DVec3,
    has_known_height: bool,
    color: Option<SurfaceColor>,
    facade: [u16; 4],
}

#[derive(Clone, Copy)]
struct Look {
    ground: f64,
    has_known_height: bool,
    color: Option<SurfaceColor>,
    facade: Facade,
}

impl Look {
    fn painted(self, color: SurfaceColor) -> Self {
        Self {
            color: Some(color),
            ..self
        }
    }
}

struct MeshBuilder {
    frame: EnuFrame,
    earcut: Earcut<f64>,
    corners: Vec<Corner>,
    indices: Vec<u32>,
    bare: Vec<Range<usize>>,
    neighbours: Neighbours,
    current: usize,
}

impl BuildingDetail {
    pub const FULL: Self = Self {
        smallest_box_m: 0.0,
        smallest_outline_m: 0.0,
        has_ornaments: true,
        has_yards: true,
        has_far_walls: false,
        is_solid: false,
    };
}

impl BuildingMesh {
    pub fn build(
        tile: TileId,
        buildings: &[Building],
        detail: BuildingDetail,
        styles: &StyleBook,
        ground_m: impl Fn(f64, f64) -> f64,
    ) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let mut builder = MeshBuilder {
            frame,
            earcut: Earcut::new(),
            corners: Vec::new(),
            indices: Vec::new(),
            bare: Vec::new(),
            neighbours: Neighbours::default(),
            current: 0,
        };
        if detail.has_ornaments {
            for building in buildings {
                let outline = builder.flatten(&building.rings[0]);
                let base = building.rings[0]
                    .first()
                    .map_or(0.0, |[longitude, latitude]| ground_m(*latitude, *longitude));
                let height = building.height_m().unwrap_or(UNKNOWN_HEIGHT_M);
                builder.neighbours.add(outline, base + height);
            }
        }
        for (index, building) in buildings.iter().enumerate() {
            builder.current = index;
            let frontage = builder.add(building, detail, styles, &ground_m);
            builder.without_relief(|builder| {
                builder.add_lots(building, frontage, detail, styles, &ground_m);
            });
        }
        let reach = builder
            .corners
            .iter()
            .fold(DVec3::ONE, |reach, corner| reach.max(corner.position.abs()));
        let quantize = |value: f64| (value.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16;
        let mut vertices: Vec<BuildingVertex> = builder
            .corners
            .iter()
            .map(|corner| BuildingVertex {
                position: (corner.position / reach).to_array().map(quantize),
                above_ground: quantize(corner.above_ground / reach.z),
                normal: corner
                    .normal
                    .to_array()
                    .map(|value| (value * f64::from(i8::MAX)).round() as i8),
                has_known_height: if corner.has_known_height { i8::MAX } else { 0 },
                color: corner
                    .color
                    .map_or([0; 4], |SurfaceColor([red, green, blue])| {
                        [red, green, blue, u8::MAX]
                    }),
                facade: corner.facade,
            })
            .collect();
        for index in builder.bare.into_iter().flatten() {
            vertices[index].has_known_height = WITHOUT_RELIEF;
        }
        Self {
            center: frame.origin,
            axes: [frame.east, frame.north, frame.up],
            reach,
            vertices,
            indices: builder.indices,
        }
    }
}

impl MeshBuilder {
    fn without_relief(&mut self, add: impl FnOnce(&mut Self)) {
        let first = self.corners.len();
        add(self);
        self.bare.push(first..self.corners.len());
    }

    fn add(
        &mut self,
        building: &Building,
        detail: BuildingDetail,
        styles: &StyleBook,
        ground_m: &impl Fn(f64, f64) -> f64,
    ) -> Frontage {
        let height = building.height_m().unwrap_or(UNKNOWN_HEIGHT_M);
        let rings: Vec<Vec<DVec2>> = building
            .rings
            .iter()
            .map(|ring| self.flatten(ring))
            .collect();
        let Some(outline) = rings.first().filter(|ring| ring.len() >= 3) else {
            return Frontage::default();
        };
        let (lowest, highest) = outline.iter().fold(
            (DVec2::INFINITY, DVec2::NEG_INFINITY),
            |(lowest, highest), point| (lowest.min(*point), highest.max(*point)),
        );
        let size = (height * lowest.distance(highest)).sqrt();
        if size < detail.smallest_box_m {
            return Frontage::default();
        }
        let shape: Vec<Vec<DVec2>> = if size < detail.smallest_outline_m {
            vec![enclosing_rectangle(outline)]
        } else {
            rings.iter().map(|ring| simplified(ring)).collect()
        };
        let grounds: Vec<f64> = building.rings[0]
            .iter()
            .map(|[longitude, latitude]| ground_m(*latitude, *longitude))
            .collect();
        let footing = Stance::of(&building.rings[0], ground_m);
        let ground = footing.floor_m;
        let clearance = building.clearance_m.filter(|clearance| *clearance < height);
        let raised = building.design.as_deref().and_then(|design| design.from_m);
        let has_plinth = clearance.is_none() && raised.is_none() && footing.needs_plinth();
        let foot = footing.lowest_m - FOUNDATION_M;
        let bottom = match clearance {
            Some(clearance) => ground + clearance,
            None if has_plinth => ground,
            None => foot,
        };
        let top = ground + height;
        let facade = Facade::of(building, area(outline));
        let look = |color| Look {
            facade,
            ground,
            has_known_height: building.height_m().is_some(),
            color,
        };
        let shape = spread(shape, f64::from(facade.seed % 8) * OVERLAP_STEP_M);
        let is_house = facade.kind == FacadeKind::House
            && building.design.is_none()
            && shape.len() == 1
            && height >= LOWEST_HOUSE_M
            && area(outline) >= SMALLEST_HOUSE_M2;
        if let Some(design) = building.design.as_deref() {
            if has_plinth {
                self.without_relief(|builder| {
                    builder.add_plinth(&shape, [foot, ground], look(building.facade));
                });
            }
            self.add_designed(
                &shape,
                design,
                styles,
                detail,
                [bottom, ground, top],
                look(None),
            );
            return Frontage::default();
        }
        let turret = (building.is_historic && building.clearance_m.is_none() && shape.len() == 1)
            .then(|| roofs::turret(&shape[0], height))
            .flatten();
        if has_plinth && (!is_house || turret.is_some()) {
            self.without_relief(|builder| {
                builder.add_plinth(&shape, [foot, ground], look(building.facade));
            });
        }
        if let Some((centre, radius)) = turret {
            self.add_walls(&shape[0], [bottom, top], look(building.facade));
            let slate = building.roof.unwrap_or(SurfaceColor(SLATE));
            self.add_roof(&shape, top, look(Some(slate)));
            self.add_turret_cap(centre, radius, top, slate, look(Some(slate)));
            return Frontage::default();
        }
        if is_house && building.clearance_m.is_none() {
            return self.add_house(
                &shape[0],
                building,
                detail,
                styles,
                house::Site {
                    heights: [bottom, ground, top],
                    marks: &outline.iter().copied().zip(grounds).collect::<Vec<_>>(),
                    ground_m,
                },
                look(None),
            );
        }
        let pitched = (building.is_historic
            && building.clearance_m.is_none()
            && roofs::suits(area(outline), height, shape.len()))
        .then(|| roofs::shape(&shape[0], facade.seed.is_multiple_of(3)))
        .flatten();
        let Some(pitched) = pitched else {
            for ring in &shape {
                self.add_walls(ring, [bottom, top], look(building.facade));
            }
            self.add_roof(&shape, top, look(building.roof));
            if building.is_historic && detail.has_ornaments && building.clearance_m.is_none() {
                let style = styles.get(facade.style);
                self.add_cornices(&shape[0], style, [ground, top], look(building.facade));
            }
            return Frontage::default();
        };
        let clay = building
            .roof
            .unwrap_or(SurfaceColor(CLAY[(facade.seed >> 4) as usize % CLAY.len()]));
        if detail.has_ornaments {
            let style = styles.get(facade.style);
            self.add_cornices(&shape[0], style, [ground, top], look(building.facade));
        }
        self.add_covering(
            &shape[0],
            pitched,
            [bottom, top],
            look(building.facade),
            look(Some(clay)),
        );
        Frontage::default()
    }

    fn add_designed(
        &mut self,
        shape: &[Vec<DVec2>],
        design: &Design,
        styles: &StyleBook,
        detail: BuildingDetail,
        [bottom, ground, top]: [f64; 3],
        look: Look,
    ) {
        let style = styles.get(design.style);
        if let Some(dome) = &design.dome {
            let outline = &shape[0];
            let centre = outline.iter().sum::<DVec2>() / outline.len() as f64;
            let from = design.from_m.map_or(ground, |height| ground + height);
            self.add_dome(
                centre,
                dome,
                detail.has_ornaments,
                [from.min(top - 1.0), top],
                look,
            );
            return;
        }
        let bottom = design.from_m.map_or(bottom, |height| ground + height);
        let roof = look.painted(design.roof.unwrap_or(style.plinth));
        let found: Vec<Run> = shape.iter().flat_map(|ring| runs(ring)).collect();
        let styled: Vec<(&Run, u16)> = found
            .iter()
            .map(|run| {
                let bearing = run.bearing();
                let index = design
                    .fronts
                    .iter()
                    .find(|front| difference(bearing, front.toward) <= front.spread / 2.0)
                    .map_or(design.style, |front| front.style);
                (run, index)
            })
            .collect();
        for (run, index) in &styled {
            self.add_run(
                run,
                [bottom, top],
                *index,
                look.painted(styles.get(*index).wall),
            );
        }
        let pitched = (design.roof_kind != RoofKind::Flat && shape.len() == 1)
            .then(|| roofs::shape(&shape[0], design.roof_kind == RoofKind::Hip))
            .flatten()
            .filter(|roof| !detail.is_solid || roof.stays_over(&shape[0]));
        match pitched {
            Some(RoofShape::Pitched {
                corners,
                ridge,
                rise_m,
            }) => {
                let gable = look.painted(style.wall);
                self.add_roof(shape, top - 0.02, roof);
                self.add_pitched(corners, ridge, [top, top + rise_m], gable, roof);
            }
            Some(inset) => {
                self.add_covering(
                    &shape[0],
                    inset,
                    [top - 0.01, top],
                    look.painted(style.wall),
                    roof,
                );
            }
            None => self.add_roof(shape, top - style.parapet_m.min(0.9), roof),
        }
        if !detail.has_ornaments {
            return;
        }
        self.add_cornices(&shape[0], style, [ground, top], look);
        for (run, index) in &styled {
            self.add_balconies(run, styles.get(*index), [ground, top], look);
        }
        self.add_crowning(&found, design, style, [ground, top], look);
        for tower in &design.towers {
            self.add_tower(&found, tower, styles, [bottom, ground], look);
        }
    }

    fn flatten(&self, ring: &[LongitudeLatitude]) -> Vec<DVec2> {
        let mut points: Vec<DVec2> = ring
            .iter()
            .map(|[longitude, latitude]| {
                let position = Geodetic::new(*latitude, *longitude, 0.0).to_ecef();
                self.frame.from_ecef(position).truncate()
            })
            .collect();
        if points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        points
    }
}
