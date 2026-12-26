use super::raster::{RASTER_CELLS, Raster};
use crate::city_details::{DetailTile, FloorKind};
use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, Street};

const TREE_CLEARANCE_M: f64 = 2.0;
pub const ROSE_MARGIN_M: f64 = 2.0;

pub struct PavingSources<'a> {
    pub details: &'a DetailTile,
    pub streets: &'a [Street],
    pub buildings: &'a [Vec<Vec<LongitudeLatitude>>],
    pub centre: &'a [Vec<LongitudeLatitude>],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Paving {
    raster: Raster,
    built: Raster,
}

impl Paving {
    pub fn build(tile: TileId, sources: &PavingSources) -> Option<Self> {
        let PavingSources {
            details,
            streets,
            buildings,
            centre,
        } = sources;
        if details.floors.is_empty() {
            return None;
        }
        let mut raster = Raster::new(tile, 0);
        let mut central = Raster::new(tile, 0);
        for zone in centre.iter() {
            central.fill(std::slice::from_ref(zone), 1);
        }
        let mut city = Raster::new(tile, 0);
        for floor in &details.floors {
            match floor.kind {
                FloorKind::Urban => city.fill(&floor.rings, 1),
                FloorKind::Lawn | FloorKind::Earth | FloorKind::Bed => {}
                _ => raster.fill(&floor.rings, 1),
            }
        }
        for index in 0..RASTER_CELLS * RASTER_CELLS {
            if city.cells[index] != 0 && central.cells[index] != 0 {
                raster.cells[index] = 1;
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
        let mut built = Raster::new(tile, 0);
        for rings in buildings.iter() {
            built.fill(rings, 1);
        }
        Some(Self { raster, built })
    }

    pub fn covers(&self, column_fraction: f64, row_fraction: f64) -> bool {
        self.raster.at(column_fraction, row_fraction) != 0
    }

    pub fn is_free_to_move_to(&self, column_fraction: f64, row_fraction: f64) -> bool {
        !self.covers(column_fraction, row_fraction)
            && self.built.at(column_fraction, row_fraction) == 0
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

    fn square(tile: TileId, from: f64, to: f64) -> Vec<Vec<LongitudeLatitude>> {
        let bounds = tile.bounds();
        vec![
            [(from, from), (to, from), (to, to), (from, to)]
                .map(|(across, down)| [bounds.longitude(across), bounds.latitude(down)])
                .to_vec(),
        ]
    }

    fn avenue() -> Street {
        let bounds = tile().bounds();
        Street {
            id: 1,
            name: None,
            class: StreetClass::Primary,
            bridge: false,
            tunnel: false,
            oneway: false,
            layer: 0,
            source_width_m: None,
            points: [0.0, 1.0]
                .map(|column| [bounds.longitude(column), bounds.latitude(0.5)])
                .to_vec(),
            marks: Default::default(),
            axis: Vec::new(),
            before: None,
            after: None,
        }
    }

    fn details(tile: TileId, kind: FloorKind) -> DetailTile {
        DetailTile {
            floors: vec![Floor {
                kind,
                order: 0,
                rings: square(tile, 0.1, 0.3),
            }],
            ..DetailTile::default()
        }
    }

    fn paving(
        tile: TileId,
        details: &DetailTile,
        buildings: &[Vec<Vec<LongitudeLatitude>>],
        centre: &[Vec<LongitudeLatitude>],
    ) -> Option<Paving> {
        Paving::build(
            tile,
            &PavingSources {
                details,
                streets: &[avenue()],
                buildings,
                centre,
            },
        )
    }

    #[test]
    fn trees_are_kept_off_streets_and_squares() {
        assert!(paving(tile(), &DetailTile::default(), &[], &[]).is_none());
        let found = paving(tile(), &details(tile(), FloorKind::Plaza), &[], &[]).unwrap();
        assert!(found.covers(0.2, 0.2) && found.covers(0.9, 0.5));
        assert!(!found.covers(0.9, 0.9));
    }

    #[test]
    fn city_blocks_are_paved_only_inside_the_centre_of_the_data() {
        let urban = details(tile(), FloorKind::Urban);
        let outside = paving(tile(), &urban, &[], &[]).unwrap();
        assert!(!outside.covers(0.2, 0.2));
        let centre = square(tile(), 0.0, 0.25);
        let inside = paving(tile(), &urban, &[], &centre).unwrap();
        assert!(inside.covers(0.2, 0.2));
        assert!(!inside.covers(0.28, 0.28));
    }

    #[test]
    fn a_moved_tree_never_lands_inside_a_building() {
        let house = square(tile(), 0.53, 0.6);
        let found = paving(
            tile(),
            &details(tile(), FloorKind::Plaza),
            std::slice::from_ref(&house),
            &[],
        )
        .unwrap();
        assert!(!found.covers(0.56, 0.56));
        assert!(!found.is_free_to_move_to(0.56, 0.56));
        assert!(found.is_free_to_move_to(0.9, 0.9));
    }
}
