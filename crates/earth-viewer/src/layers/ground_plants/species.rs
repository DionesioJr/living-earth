#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plant {
    Meadow,
    DryGrass,
    Tuft,
    Lawn,
    Reeds,
    Shrub,
    TwigShrub,
    WhiteBush,
    Hibiscus,
    Bougainvillea,
    DryBush,
    Fern,
    Taro,
    Heliconia,
    Banana,
    Periwinkle,
    YellowFlower,
    Creeper,
    Litter,
    Herb,
}

pub const PLANTS: [Plant; 20] = [
    Plant::Meadow,
    Plant::DryGrass,
    Plant::Tuft,
    Plant::Lawn,
    Plant::Reeds,
    Plant::Shrub,
    Plant::TwigShrub,
    Plant::WhiteBush,
    Plant::Hibiscus,
    Plant::Bougainvillea,
    Plant::DryBush,
    Plant::Fern,
    Plant::Taro,
    Plant::Heliconia,
    Plant::Banana,
    Plant::Periwinkle,
    Plant::YellowFlower,
    Plant::Creeper,
    Plant::Litter,
    Plant::Herb,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub near_m: f64,
    pub end_m: f64,
    pub thinning: f64,
    pub detail_m: [f64; 2],
}

const REACHES: [Reach; 7] = [
    Reach {
        near_m: 15.0,
        end_m: 150.0,
        thinning: 1.35,
        detail_m: [9.0, 28.0],
    },
    Reach {
        near_m: 12.0,
        end_m: 85.0,
        thinning: 1.6,
        detail_m: [9.0, 26.0],
    },
    Reach {
        near_m: 9.0,
        end_m: 50.0,
        thinning: 1.5,
        detail_m: [6.0, 18.0],
    },
    Reach {
        near_m: 90.0,
        end_m: 240.0,
        thinning: 1.0,
        detail_m: [18.0, 55.0],
    },
    Reach {
        near_m: 30.0,
        end_m: 100.0,
        thinning: 1.3,
        detail_m: [14.0, 42.0],
    },
    Reach {
        near_m: 10.0,
        end_m: 40.0,
        thinning: 1.5,
        detail_m: [8.0, 18.0],
    },
    Reach {
        near_m: 90.0,
        end_m: 240.0,
        thinning: 1.0,
        detail_m: [30.0, 80.0],
    },
];

pub const FARTHEST_PLANT_M: f64 = 240.0;

impl Plant {
    pub fn group(self) -> u8 {
        match self {
            Self::Meadow | Self::DryGrass => 0,
            Self::Tuft | Self::Herb => 1,
            Self::Lawn => 2,
            Self::Shrub
            | Self::TwigShrub
            | Self::WhiteBush
            | Self::Hibiscus
            | Self::Bougainvillea
            | Self::DryBush => 3,
            Self::Fern | Self::Periwinkle | Self::YellowFlower | Self::Creeper => 4,
            Self::Litter => 5,
            Self::Reeds | Self::Taro | Self::Heliconia | Self::Banana => 6,
        }
    }

    pub fn reach(self) -> Reach {
        REACHES[usize::from(self.group())]
    }
}

impl Reach {
    pub fn kept(&self, distance_m: f64) -> f64 {
        let thinned = (self.near_m / distance_m.max(0.001))
            .powf(self.thinning)
            .min(1.0);
        let fade = ((distance_m - self.end_m * 0.7) / (self.end_m * 0.3)).clamp(0.0, 1.0);
        thinned * (1.0 - fade * fade * (3.0 - 2.0 * fade))
    }

    pub fn detail(&self, distance_m: f64) -> usize {
        self.detail_m
            .iter()
            .filter(|limit| distance_m > **limit)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_table_matches_the_reaches() {
        let shader = include_str!("../../shaders/ground_plants.wgsl");
        for reach in REACHES {
            let row = format!(
                "vec3<f32>({:.1}, {:.1}, {})",
                reach.near_m,
                reach.end_m,
                format_args!("{:?}", reach.thinning)
            );
            assert!(shader.contains(&row), "{row}");
        }
    }

    #[test]
    fn plants_thin_out_and_vanish_with_distance() {
        for plant in PLANTS {
            let reach = plant.reach();
            assert_eq!(reach.kept(1.0), 1.0);
            assert_eq!(reach.kept(reach.end_m), 0.0);
            assert!(reach.kept(reach.near_m * 2.0) <= 1.0);
            assert!(reach.end_m <= FARTHEST_PLANT_M);
            assert_eq!(reach.detail(1.0), 0);
            assert_eq!(reach.detail(reach.end_m), 2);
        }
    }
}
