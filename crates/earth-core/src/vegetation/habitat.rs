use super::raster::{RASTER_CELLS, Raster};
use crate::city_details::{DetailTile, FloorKind, floor_lift_m};
use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, Street};

const SIDEWALK_M: f64 = 1.5;
const TREE_CLEARANCE_M: f64 = 2.0;
const BANK_M: f64 = 6.0;
const ROSE_MARGIN_M: f64 = 2.0;
const GARDEN_M: f64 = 4.0;
const VEGETATION_TREE: u8 = 1;
const HISTORIC_CENTRE: [f64; 4] = [-34.896, -8.074, -34.866, -8.050];
const VEGETATION_MANGROVE: u8 = 2;
const VEGETATION_GRASS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Ground {
    Bare,
    Water,
    Built,
    Wild,
    Sparse,
    Lawn,
    Understory,
    Mangrove,
    Waterside,
    Garden,
    Creeper,
}

impl Ground {
    const ALL: [Self; 11] = [
        Self::Bare,
        Self::Water,
        Self::Built,
        Self::Wild,
        Self::Sparse,
        Self::Lawn,
        Self::Understory,
        Self::Mangrove,
        Self::Waterside,
        Self::Garden,
        Self::Creeper,
    ];

    fn of(value: u8) -> Self {
        Self::ALL
            .get(usize::from(value))
            .copied()
            .unwrap_or(Self::Bare)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObservedGround {
    Grass,
    Soil,
    Concrete,
    Sand,
    Asphalt,
}

pub struct HabitatSources<'a> {
    pub observed: &'a dyn Fn(f64, f64) -> Option<ObservedGround>,
    pub vegetation: &'a dyn Fn(f64, f64) -> u8,
    pub is_water: &'a dyn Fn(f64, f64) -> bool,
    pub details: &'a DetailTile,
    pub streets: &'a [Street],
    pub buildings: &'a [Vec<Vec<LongitudeLatitude>>],
}

pub struct Habitat {
    raster: Raster,
}

fn base(observed: Option<ObservedGround>, vegetation: u8) -> Ground {
    if vegetation == VEGETATION_MANGROVE {
        return Ground::Mangrove;
    }
    let shaded = vegetation == VEGETATION_TREE;
    match observed {
        Some(ObservedGround::Grass) if shaded => Ground::Understory,
        Some(ObservedGround::Grass) => Ground::Wild,
        Some(ObservedGround::Soil) if shaded => Ground::Understory,
        Some(ObservedGround::Soil) if vegetation == VEGETATION_GRASS => Ground::Wild,
        Some(ObservedGround::Soil) => Ground::Sparse,
        Some(ObservedGround::Sand) if vegetation == VEGETATION_GRASS => Ground::Creeper,
        None if shaded => Ground::Understory,
        None if vegetation == VEGETATION_GRASS => Ground::Wild,
        _ => Ground::Bare,
    }
}

fn floor_ground(kind: FloorKind) -> Ground {
    match kind {
        FloorKind::Lawn => Ground::Lawn,
        FloorKind::Earth => Ground::Sparse,
        FloorKind::Bed => Ground::Garden,
        FloorKind::Water => Ground::Water,
        _ => Ground::Bare,
    }
}

fn is_open(cell: u8) -> bool {
    matches!(
        Ground::of(cell),
        Ground::Wild | Ground::Sparse | Ground::Understory
    )
}

impl Habitat {
    pub fn build(tile: TileId, sources: &HabitatSources) -> Self {
        let bounds = tile.bounds();
        let mut raster = Raster::new(tile, Ground::Bare as u8);
        for row in 0..RASTER_CELLS {
            let latitude = bounds.latitude((row as f64 + 0.5) / RASTER_CELLS as f64);
            for column in 0..RASTER_CELLS {
                let longitude = bounds.longitude((column as f64 + 0.5) / RASTER_CELLS as f64);
                let ground = if (sources.is_water)(latitude, longitude) {
                    Ground::Water
                } else {
                    base(
                        (sources.observed)(latitude, longitude),
                        (sources.vegetation)(latitude, longitude),
                    )
                };
                raster.cells[row * RASTER_CELLS + column] = ground as u8;
            }
        }
        let mut floors: Vec<_> = sources.details.floors.iter().collect();
        floors.sort_by(|a, b| {
            floor_lift_m(a.kind, a.order).total_cmp(&floor_lift_m(b.kind, b.order))
        });
        for floor in floors {
            raster.fill(&floor.rings, floor_ground(floor.kind) as u8);
        }
        for rose in &sources.details.roses {
            raster.disc(
                rose.center,
                rose.radius_m + ROSE_MARGIN_M,
                Ground::Bare as u8,
            );
        }
        for rings in sources.buildings {
            raster.fill(rings, Ground::Built as u8);
        }
        for street in sources.streets.iter().filter(|street| !street.tunnel) {
            let half = street.width_m() / 2.0 + SIDEWALK_M;
            raster.stroke(&street.points, half, Ground::Built as u8);
        }
        let banks = raster.near(BANK_M, |cell| cell == Ground::Water as u8);
        let yards = raster.near(GARDEN_M, |cell| cell == Ground::Built as u8);
        for ((cell, is_bank), is_yard) in raster.cells.iter_mut().zip(banks).zip(yards) {
            if is_open(*cell) && is_bank {
                *cell = Ground::Waterside as u8;
            } else if is_open(*cell) && is_yard {
                *cell = Ground::Garden as u8;
            }
        }
        Self { raster }
    }

    pub fn at(&self, column_fraction: f64, row_fraction: f64) -> Ground {
        Ground::of(self.raster.at(column_fraction, row_fraction))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Paving {
    raster: Raster,
}

impl Paving {
    pub fn build(tile: TileId, details: &DetailTile, streets: &[Street]) -> Option<Self> {
        if details.floors.is_empty() {
            return None;
        }
        let mut raster = Raster::new(tile, 0);
        let bounds = tile.bounds();
        let [west, south, east, north] = HISTORIC_CENTRE;
        let is_central = (west..=east).contains(&bounds.longitude(0.5))
            && (south..=north).contains(&bounds.latitude(0.5));
        for floor in &details.floors {
            let is_free = match floor.kind {
                FloorKind::Urban => !is_central,
                kind => matches!(kind, FloorKind::Lawn | FloorKind::Earth | FloorKind::Bed),
            };
            if !is_free {
                raster.fill(&floor.rings, 1);
            }
        }
        for rose in &details.roses {
            raster.disc(rose.center, rose.radius_m + ROSE_MARGIN_M, 1);
        }
        for street in streets
            .iter()
            .filter(|street| !street.tunnel && !street.bridge)
        {
            let half = street.width_m() / 2.0 + TREE_CLEARANCE_M;
            raster.stroke(&street.points, half, 1);
        }
        Some(Self { raster })
    }

    pub fn covers(&self, column_fraction: f64, row_fraction: f64) -> bool {
        self.raster.at(column_fraction, row_fraction) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city_details::Floor;
    use crate::vector_tiles::StreetClass;

    fn tile() -> TileId {
        TileId::containing(14, -8.05, -34.9)
    }

    fn point(column: f64, row: f64) -> LongitudeLatitude {
        let bounds = tile().bounds();
        [bounds.longitude(column), bounds.latitude(row)]
    }

    fn square(from: f64, to: f64) -> Vec<Vec<LongitudeLatitude>> {
        vec![vec![
            point(from, from),
            point(to, from),
            point(to, to),
            point(from, to),
        ]]
    }

    fn avenue() -> Street {
        Street {
            id: 1,
            name: None,
            class: StreetClass::Primary,
            bridge: false,
            tunnel: false,
            oneway: false,
            layer: 0,
            source_width_m: None,
            points: vec![point(0.0, 0.5), point(1.0, 0.5)],
            marks: Default::default(),
        }
    }

    fn details(kind: FloorKind) -> DetailTile {
        DetailTile {
            floors: vec![Floor {
                kind,
                order: 0,
                rings: square(0.1, 0.3),
            }],
            ..DetailTile::default()
        }
    }

    #[test]
    fn plants_stay_off_streets_buildings_paving_and_water() {
        let lake = tile().bounds();
        let lawn = details(FloorKind::Lawn);
        let habitat = Habitat::build(
            tile(),
            &HabitatSources {
                observed: &|_, _| Some(ObservedGround::Grass),
                vegetation: &|_, _| 0,
                is_water: &|latitude, longitude| {
                    let (column, row) = lake.fractions(latitude, longitude);
                    (0.7..0.8).contains(&column) && (0.7..0.8).contains(&row)
                },
                details: &lawn,
                streets: &[avenue()],
                buildings: &[square(0.4, 0.45)],
            },
        );
        assert_eq!(habitat.at(0.2, 0.2), Ground::Lawn);
        assert_eq!(habitat.at(0.5, 0.5), Ground::Built);
        assert_eq!(habitat.at(0.42, 0.42), Ground::Built);
        assert_eq!(habitat.at(0.75, 0.75), Ground::Water);
        assert_eq!(habitat.at(0.6, 0.2), Ground::Wild);
        assert_eq!(habitat.at(0.6975, 0.75), Ground::Waterside);
    }

    #[test]
    fn observed_paving_and_bare_sand_grow_nothing() {
        for observed in [
            ObservedGround::Concrete,
            ObservedGround::Asphalt,
            ObservedGround::Sand,
        ] {
            assert_eq!(base(Some(observed), 0), Ground::Bare);
        }
        assert_eq!(base(Some(ObservedGround::Sand), 3), Ground::Creeper);
        assert_eq!(base(Some(ObservedGround::Grass), 1), Ground::Understory);
    }

    #[test]
    fn trees_are_kept_off_streets_and_squares_of_the_centre_only() {
        assert!(Paving::build(tile(), &DetailTile::default(), &[avenue()]).is_none());
        let paving = Paving::build(tile(), &details(FloorKind::Plaza), &[avenue()]).unwrap();
        assert!(paving.covers(0.2, 0.2) && paving.covers(0.9, 0.5));
        assert!(!paving.covers(0.9, 0.9));
        let pavement = Paving::build(tile(), &details(FloorKind::Urban), &[]).unwrap();
        assert!(!pavement.covers(0.2, 0.2));
        let centre = TileId::containing(14, -8.0618, -34.871);
        let mut downtown = details(FloorKind::Urban);
        let bounds = centre.bounds();
        downtown.floors[0].rings = vec![
            [(0.1, 0.1), (0.3, 0.1), (0.3, 0.3), (0.1, 0.3)]
                .map(|(across, down)| [bounds.longitude(across), bounds.latitude(down)])
                .to_vec(),
        ];
        assert!(
            Paving::build(centre, &downtown, &[])
                .unwrap()
                .covers(0.2, 0.2)
        );
    }
}
