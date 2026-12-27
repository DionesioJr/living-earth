mod ceramics;
mod kinds;
mod lathe;
mod marco;
mod monuments;
mod park;
mod roadside;
mod rocks;
mod sign;
mod singer;
mod squares;
mod totems;

use std::ops::Range;

use glam::DVec2;

pub use self::kinds::PropKind;
use super::builder::{Builder, Color, DetailVertex, LAMP_GLASS, PLAIN, Point, rectangle, ring};

const DARK_IRON: Color = [0.025, 0.045, 0.04];
const GALVANISED: Color = [0.27, 0.29, 0.30];
const WARM_GLASS: Color = [0.85, 0.66, 0.36];
const COOL_GLASS: Color = [0.80, 0.82, 0.78];
const WOOD: Color = [0.19, 0.095, 0.035];
const SIGNAL_BODY: Color = [0.02, 0.022, 0.025];
const SIGNAL_LIGHTS: [Color; 3] = [[0.55, 0.02, 0.015], [0.5, 0.3, 0.01], [0.01, 0.4, 0.09]];
const STOP_BLUE: Color = [0.02, 0.10, 0.34];
const GRANITE: Color = [0.24, 0.23, 0.22];
const PLANTER_STONE: Color = [0.33, 0.31, 0.28];
const PALM_TRUNK: Color = [0.14, 0.11, 0.07];
const PALM_LEAF: Color = [0.045, 0.13, 0.03];

pub struct PropModel {
    pub vertices: Vec<DetailVertex>,
    pub indices: Vec<u32>,
    pub ranges: Vec<Range<u32>>,
    pub far: Vec<Range<u32>>,
    pub shelter: Range<u32>,
    pub light_pool: Range<u32>,
}

impl PropKind {
    pub const ALL: [Self; 82] = [
        Self::Lamp,
        Self::Arm,
        Self::Lantern,
        Self::Globe,
        Self::Petal,
        Self::Floodlight,
        Self::Signal,
        Self::Bench,
        Self::BusStop,
        Self::Statue,
        Self::Bust,
        Self::RioBranco,
        Self::Obelisk,
        Self::Monument,
        Self::Fountain,
        Self::Crab,
        Self::CrystalColumn,
        Self::Flagpole,
        Self::RecifeSign,
        Self::WaterStairs,
        Self::Gate,
        Self::WasteBin,
        Self::Gazebo,
        Self::Bandstand,
        Self::Playground,
        Self::Gym,
        Self::Sculpture,
        Self::Goal,
        Self::GoalLarge,
        Self::Hoop,
        Self::Net,
        Self::Baobab,
        Self::IronFountain,
        Self::TwinArm,
        Self::StopSign,
        Self::GiveWaySign,
        Self::SpeedSign,
        Self::RoadSign,
        Self::SpeedCamera,
        Self::RecyclingBin,
        Self::PostBox,
        Self::Bollard,
        Self::Hydrant,
        Self::BikeRack,
        Self::StoneBlock,
        Self::PalmPlanter,
        Self::PalmPit,
        Self::GraniteBench,
        Self::Drum,
        Self::MapPlaque,
        Self::PoleBins,
        Self::DrumFigure,
        Self::ConcreteBollard,
        Self::Serpent,
        Self::BirdPlinth,
        Self::VeiledFigure,
        Self::Portal,
        Self::PillarTall,
        Self::PillarShort,
        Self::MapPanel,
        Self::Platform,
        Self::CrownedBirdWhite,
        Self::CrownedBustOrange,
        Self::CrownedBirdClay,
        Self::CrownedBustWhite,
        Self::TotemBeads,
        Self::TotemBird,
        Self::TotemBust,
        Self::TotemHorns,
        Self::TotemWoman,
        Self::TotemEgg,
        Self::TwinFigure,
        Self::GreenBeast,
        Self::RockLarge,
        Self::RockRound,
        Self::RockFlat,
        Self::RockSmall,
        Self::RockShard,
        Self::QuayStub,
        Self::BigBin,
        Self::UtilityPole,
        Self::DrainGrate,
    ];

    pub fn reach_m(self) -> f64 {
        match self {
            Self::Lamp | Self::Arm | Self::Lantern | Self::Globe | Self::Petal | Self::TwinArm => {
                420.0
            }
            Self::StopSign | Self::GiveWaySign | Self::SpeedSign | Self::RoadSign => 300.0,
            Self::SpeedCamera | Self::RecyclingBin => 300.0,
            Self::PostBox | Self::Bollard | Self::Hydrant | Self::BikeRack => 180.0,
            Self::Signal | Self::Bench | Self::BusStop | Self::Fountain => 380.0,
            Self::Statue | Self::Bust | Self::Monument | Self::Crab | Self::WaterStairs => 900.0,
            Self::RioBranco | Self::Flagpole | Self::Floodlight | Self::RecifeSign => 1_200.0,
            Self::Obelisk | Self::CrystalColumn => 4_000.0,
            Self::WasteBin => 200.0,
            Self::Gate | Self::Playground | Self::Gym | Self::Net => 420.0,
            Self::Goal | Self::GoalLarge | Self::Hoop | Self::Sculpture | Self::Gazebo => 700.0,
            Self::Bandstand => 1_200.0,
            Self::Baobab => 4_000.0,
            Self::IronFountain => 900.0,
            Self::StoneBlock => 180.0,
            Self::PalmPlanter => 420.0,
            Self::PalmPit | Self::Drum | Self::PoleBins | Self::ConcreteBollard => 220.0,
            Self::GraniteBench | Self::MapPlaque | Self::MapPanel | Self::BirdPlinth => 380.0,
            Self::DrumFigure | Self::Serpent | Self::GreenBeast | Self::TwinFigure => 900.0,
            Self::TotemBeads
            | Self::TotemBird
            | Self::TotemBust
            | Self::TotemHorns
            | Self::TotemWoman
            | Self::TotemEgg => 900.0,
            Self::VeiledFigure | Self::Portal | Self::Platform => 1_200.0,
            Self::PillarTall
            | Self::PillarShort
            | Self::CrownedBirdWhite
            | Self::CrownedBustOrange
            | Self::CrownedBirdClay
            | Self::CrownedBustWhite => 1_500.0,
            Self::RockSmall | Self::RockShard => 450.0,
            Self::QuayStub | Self::DrainGrate => 160.0,
            Self::BigBin => 260.0,
            Self::UtilityPole => 600.0,
            Self::RockLarge | Self::RockRound | Self::RockFlat => 1_800.0,
        }
    }

    pub fn model_length_m(self) -> Option<f32> {
        match self {
            Self::RecifeSign => Some(11.4),
            Self::Bandstand => Some(8.0),
            Self::Net => Some(9.0),
            Self::IronFountain => Some(14.0),
            Self::RockLarge
            | Self::RockRound
            | Self::RockFlat
            | Self::RockSmall
            | Self::RockShard => Some(1.0),
            _ => None,
        }
    }

    pub fn light_pool_m(self) -> f64 {
        match self {
            Self::Lantern | Self::Globe => 6.0,
            Self::Lamp | Self::Arm => 9.0,
            Self::Petal | Self::TwinArm => 12.0,
            Self::Floodlight => 28.0,
            _ => 0.0,
        }
    }
}

pub(super) fn at(x: f64, y: f64, z: f64) -> Point {
    Point::new(DVec2::new(x, y), 0.0, z)
}

pub(super) fn column(
    builder: &mut Builder,
    centre: [f64; 2],
    height: [f64; 2],
    radius: f64,
    color: Color,
) {
    builder.prism(
        &ring(DVec2::from_array(centre), radius, 6),
        at(0.0, 0.0, 0.0),
        height,
        color,
        PLAIN,
    );
}

pub(super) fn block(
    builder: &mut Builder,
    centre: [f64; 2],
    size: [f64; 2],
    height: [f64; 2],
    color: Color,
) {
    builder.prism(
        &rectangle(DVec2::from_array(centre), DVec2::Y, size[0], size[1]),
        at(0.0, 0.0, 0.0),
        height,
        color,
        PLAIN,
    );
}

fn glass(builder: &mut Builder, centre: [f64; 2], height: [f64; 2], radius: f64, color: Color) {
    builder.prism(
        &ring(DVec2::from_array(centre), radius, 6),
        at(0.0, 0.0, 0.0),
        height,
        color,
        LAMP_GLASS,
    );
}

fn street_furniture(builder: &mut Builder, kind: PropKind) {
    match kind {
        PropKind::Lamp => {
            column(builder, [0.0, 0.0], [0.0, 7.0], 0.09, GALVANISED);
            block(builder, [0.0, 0.45], [0.12, 0.9], [6.92, 7.02], GALVANISED);
            block(builder, [0.0, 0.95], [0.34, 0.6], [6.86, 7.04], GALVANISED);
            glass(builder, [0.0, 0.95], [6.80, 6.86], 0.17, COOL_GLASS);
        }
        PropKind::Arm => {
            column(builder, [0.0, 0.0], [0.0, 8.4], 0.11, GALVANISED);
            builder.beam(
                [at(0.0, 0.0, 8.3), at(0.0, 0.9, 9.0)],
                0.12,
                0.12,
                GALVANISED,
                PLAIN,
            );
            builder.beam(
                [at(0.0, 0.9, 9.0), at(0.0, 2.0, 9.05)],
                0.12,
                0.12,
                GALVANISED,
                PLAIN,
            );
            block(builder, [0.0, 2.2], [0.36, 0.7], [8.95, 9.15], GALVANISED);
            glass(builder, [0.0, 2.2], [8.89, 8.95], 0.18, COOL_GLASS);
        }
        PropKind::Lantern => {
            column(builder, [0.0, 0.0], [0.0, 0.5], 0.17, DARK_IRON);
            column(builder, [0.0, 0.0], [0.5, 3.4], 0.065, DARK_IRON);
            block(builder, [0.0, 0.0], [0.7, 0.07], [3.02, 3.09], DARK_IRON);
            column(builder, [0.0, 0.0], [3.4, 3.48], 0.2, DARK_IRON);
            glass(builder, [0.0, 0.0], [3.48, 3.96], 0.17, WARM_GLASS);
            column(builder, [0.0, 0.0], [3.96, 4.07], 0.26, DARK_IRON);
            column(builder, [0.0, 0.0], [4.07, 4.3], 0.07, DARK_IRON);
        }
        PropKind::Globe => {
            column(builder, [0.0, 0.0], [0.0, 4.0], 0.07, DARK_IRON);
            glass(builder, [0.0, 0.0], [4.0, 4.1], 0.14, WARM_GLASS);
            glass(builder, [0.0, 0.0], [4.1, 4.32], 0.22, WARM_GLASS);
            glass(builder, [0.0, 0.0], [4.32, 4.42], 0.14, WARM_GLASS);
        }
        PropKind::Petal => {
            column(builder, [0.0, 0.0], [0.0, 10.0], 0.13, GALVANISED);
            for (x, y) in [(0.0, 0.75), (0.65, -0.38), (-0.65, -0.38)] {
                builder.beam(
                    [at(0.0, 0.0, 9.9), at(x, y, 10.0)],
                    0.09,
                    0.09,
                    GALVANISED,
                    PLAIN,
                );
                column(builder, [x, y], [9.95, 10.15], 0.24, GALVANISED);
                glass(builder, [x, y], [9.88, 9.95], 0.2, COOL_GLASS);
            }
        }
        PropKind::Floodlight => {
            column(builder, [0.0, 0.0], [0.0, 20.0], 0.15, GALVANISED);
            for height in [17.4, 18.6, 19.8] {
                block(
                    builder,
                    [0.0, 0.0],
                    [1.3, 0.1],
                    [height, height + 0.1],
                    GALVANISED,
                );
                for x in [-0.48, 0.48] {
                    block(
                        builder,
                        [x, 0.12],
                        [0.42, 0.2],
                        [height - 0.28, height + 0.08],
                        SIGNAL_BODY,
                    );
                    glass(builder, [x, 0.24], [height - 0.2, height], 0.14, COOL_GLASS);
                }
            }
        }
        PropKind::Signal => {
            column(builder, [0.0, 0.0], [0.0, 3.6], 0.09, GALVANISED);
            block(builder, [0.0, 0.0], [0.34, 0.3], [2.7, 3.75], SIGNAL_BODY);
            for (index, color) in (0_u32..).zip(SIGNAL_LIGHTS) {
                let top = 3.68 - f64::from(index) * 0.33;
                block(builder, [0.0, 0.155], [0.2, 0.04], [top - 0.22, top], color);
            }
        }
        PropKind::Bench => {
            for x in [-0.75, 0.75] {
                block(builder, [x, 0.0], [0.1, 0.45], [0.0, 0.42], DARK_IRON);
                block(builder, [x, -0.24], [0.08, 0.07], [0.42, 0.92], DARK_IRON);
            }
            block(builder, [0.0, 0.02], [1.8, 0.46], [0.42, 0.48], WOOD);
            block(builder, [0.0, -0.23], [1.8, 0.05], [0.62, 0.9], WOOD);
        }
        PropKind::StoneBlock => {
            block(builder, [0.0, 0.0], [0.5, 0.5], [0.0, 0.45], GRANITE);
            block(builder, [0.0, 0.0], [0.38, 0.38], [0.45, 0.52], GRANITE);
        }
        PropKind::PalmPlanter => palm_planter(builder),
        PropKind::BusStop => {
            column(builder, [1.4, 0.0], [0.0, 2.7], 0.05, GALVANISED);
            block(builder, [1.4, 0.0], [0.5, 0.05], [2.2, 2.72], STOP_BLUE);
        }
        _ => {}
    }
}

fn palm_planter(builder: &mut Builder) {
    column(builder, [0.0, 0.0], [0.0, 0.75], 0.42, PLANTER_STONE);
    column(builder, [0.0, 0.0], [0.75, 0.8], 0.36, WOOD);
    column(builder, [0.0, 0.0], [0.8, 2.9], 0.09, PALM_TRUNK);
    for leaf in 0..9 {
        let angle = f64::from(leaf) / 9.0 * std::f64::consts::TAU;
        let (east, north) = (angle.cos(), angle.sin());
        let rise = if leaf % 2 == 0 { 0.55 } else { 0.3 };
        let middle = at(east * 0.65, north * 0.65, 2.9 + rise);
        let tip = at(east * 1.35, north * 1.35, 2.55 + rise * 0.6);
        builder.beam([at(0.0, 0.0, 2.85), middle], 0.22, 0.04, PALM_LEAF, PLAIN);
        builder.beam([middle, tip], 0.16, 0.03, PALM_LEAF, PLAIN);
    }
}

fn shelter(builder: &mut Builder) {
    for (x, y) in [(-1.3, -0.7), (1.0, -0.7)] {
        column(builder, [x, y], [0.0, 2.4], 0.05, GALVANISED);
    }
    block(builder, [-0.15, -0.3], [2.9, 1.5], [2.4, 2.5], GALVANISED);
    block(builder, [-0.15, -0.75], [2.4, 0.05], [0.9, 2.1], STOP_BLUE);
    block(
        builder,
        [-0.15, -0.45],
        [2.1, 0.35],
        [0.45, 0.52],
        GALVANISED,
    );
}

fn light_pool(builder: &mut Builder) {
    let rim = ring(DVec2::ZERO, 1.0, 12);
    for (index, start) in rim.iter().enumerate() {
        let end = rim[(index + 1) % rim.len()];
        builder.triangle(
            [
                at(0.0, 0.0, 0.0),
                at(start.x, start.y, 0.0),
                at(end.x, end.y, 0.0),
            ],
            WARM_GLASS,
            PLAIN,
        );
    }
}

pub fn models() -> PropModel {
    let mut builder = Builder::default();
    let add = |builder: &mut Builder, draw: &dyn Fn(&mut Builder)| {
        let first = builder.indices.len() as u32;
        draw(builder);
        first..builder.indices.len() as u32
    };
    let ranges: Vec<Range<u32>> = PropKind::ALL
        .iter()
        .map(|kind| {
            add(&mut builder, &|builder| {
                street_furniture(builder, *kind);
                monuments::draw(builder, *kind);
                marco::draw(builder, *kind);
                ceramics::draw(builder, *kind);
                totems::draw(builder, *kind);
                match kind {
                    PropKind::CrystalColumn => park::crystal_column(builder),
                    PropKind::DrumFigure => singer::draw(builder),
                    _ => {}
                }
                rocks::draw(builder, *kind);
                squares::draw(builder, *kind);
                roadside::draw(builder, *kind);
                if *kind == PropKind::RecifeSign {
                    sign::draw(builder);
                }
            })
        })
        .collect();
    let far = PropKind::ALL
        .iter()
        .zip(&ranges)
        .map(|(kind, near)| {
            let first = builder.indices.len() as u32;
            if rocks::draw_far(&mut builder, *kind) {
                first..builder.indices.len() as u32
            } else {
                near.clone()
            }
        })
        .collect();
    let shelter = add(&mut builder, &shelter);
    let light_pool = add(&mut builder, &light_pool);
    PropModel {
        vertices: builder.vertices,
        indices: builder.indices,
        ranges,
        far,
        shelter,
        light_pool,
    }
}
