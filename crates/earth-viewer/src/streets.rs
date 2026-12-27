use std::collections::HashMap;
use std::path::{Path, PathBuf};

use earth_core::data_file::DataError;
use earth_core::streets::StreetMesh;
use earth_core::tile::TileId;
use earth_core::vector_tiles::{
    Place, PlaceKind, Street, StreetClass, StreetStore, remove_duplicate_places,
};
use glam::DVec3;

use crate::layers::streets::StreetRibbons;
use crate::names::{NameStyle, NamedPoint};
use crate::renderer::Gpu;
use crate::tile_stream::TileSource;

pub const CREDIT: &str = "Texturas do chão das ruas: Poly Haven (CC0)";
const REACHES_M: [f64; 3] = [5_000.0, 12_000.0, 20_000.0];
const DETAILS_WITH_NAMES: usize = 2;
const AVENUE_PRIORITY: u32 = 200;
const STREET_PRIORITY: u32 = 300;

pub struct StreetBlock {
    pub ribbons: Option<StreetRibbons>,
    pub names: Vec<NamedPoint>,
}

impl TileSource for StreetStore {
    type Block = StreetBlock;

    fn reaches_m(&self) -> &'static [f64] {
        &REACHES_M
    }

    fn covers(&self, tile: TileId) -> bool {
        self.covers(tile)
    }

    fn bytes(block: &StreetBlock) -> u64 {
        block.ribbons.as_ref().map_or(0, StreetRibbons::bytes)
    }

    fn load(
        &self,
        tile: TileId,
        detail: usize,
        gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<StreetBlock>, DataError> {
        let content = self.load(tile)?;
        let lowest_class = [
            StreetClass::Path,
            StreetClass::Tertiary,
            StreetClass::Primary,
        ][detail];
        let mesh = StreetMesh::build(tile, &content.streets, lowest_class.draw_order(), ground_m);
        let names = if detail < DETAILS_WITH_NAMES {
            let places = remove_duplicate_places(content.places);
            let mut names: Vec<NamedPoint> = places.iter().map(place_name).collect();
            names.extend(street_names(&content.streets));
            names
        } else {
            Vec::new()
        };
        Ok(Some(StreetBlock {
            ribbons: StreetRibbons::upload(gpu, &mesh),
            names,
        }))
    }
}

pub fn regions_folder(regions: &Path) -> PathBuf {
    std::env::var_os("EARTH_STREETS").map_or_else(|| regions.to_path_buf(), PathBuf::from)
}

pub fn notes<'a>(
    blocks: impl Iterator<Item = &'a StreetBlock>,
    eye: DVec3,
) -> impl Iterator<Item = &'static str> {
    let ribbons: Vec<&StreetRibbons> = blocks.filter_map(|block| block.ribbons.as_ref()).collect();
    let near = ribbons.iter().any(|ribbons| ribbons.is_near(eye));
    let estimated = ribbons
        .iter()
        .any(|ribbons| ribbons.shows_estimates_from(eye));
    [
        near.then_some("Desgaste do piso das ruas: ilustrativo"),
        estimated
            .then_some("Piso de parte das ruas residenciais: estimado pelas vizinhas mapeadas"),
    ]
    .into_iter()
    .flatten()
}

fn place_name(place: &Place) -> NamedPoint {
    let (priority, reach_m) = match place.kind {
        PlaceKind::City | PlaceKind::Town => (20, 30_000.0),
        PlaceKind::Village | PlaceKind::Aerodrome | PlaceKind::Peak => (100, 12_000.0),
        PlaceKind::Suburb | PlaceKind::Beach => (110, 8_000.0),
        PlaceKind::Quarter | PlaceKind::Neighbourhood | PlaceKind::Hamlet => (120, 4_000.0),
    };
    NamedPoint::new(
        &place.name,
        place.point,
        priority,
        reach_m,
        NameStyle::Local,
    )
}

pub fn street_names(streets: &[Street]) -> Vec<NamedPoint> {
    let mut longest: HashMap<&str, (&Street, f64)> = HashMap::new();
    for street in streets {
        let Some(name) = street.name.as_deref().filter(|_| !street.tunnel) else {
            continue;
        };
        let length = length_deg(street);
        let entry = longest.entry(name).or_insert((street, length));
        if length > entry.1 {
            *entry = (street, length);
        }
    }
    longest
        .into_iter()
        .map(|(name, (street, _))| {
            let order = street.class.draw_order();
            let (priority, reach_m) = if order >= StreetClass::PrimaryLink.draw_order() {
                (AVENUE_PRIORITY, 4_000.0)
            } else if order >= StreetClass::TertiaryLink.draw_order() {
                (AVENUE_PRIORITY + 10, 1_500.0)
            } else {
                (STREET_PRIORITY, 500.0)
            };
            let middle = street.points[street.points.len() / 2];
            NamedPoint::new(name, middle, priority, reach_m, NameStyle::Street)
        })
        .collect()
}

fn length_deg(street: &Street) -> f64 {
    street
        .points
        .windows(2)
        .map(|pair| (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn street(name: &str, class: StreetClass, points: Vec<[f64; 2]>) -> Street {
        Street {
            id: 1,
            name: Some(name.to_owned()),
            class,
            bridge: false,
            tunnel: false,
            oneway: false,
            layer: 0,
            source_width_m: None,
            points,
            marks: Default::default(),
            axis: Vec::new(),
            before: None,
            after: None,
        }
    }

    #[test]
    fn a_street_split_in_pieces_gets_one_name_on_the_longest() {
        let short = vec![[0.0, 0.0], [0.001, 0.0]];
        let long = vec![[0.001, 0.0], [0.005, 0.0], [0.009, 0.0]];
        let names = street_names(&[
            street("Avenida Boa Viagem", StreetClass::Primary, short),
            street("Avenida Boa Viagem", StreetClass::Primary, long),
        ]);
        assert_eq!(names.len(), 1);
        assert_eq!(names[0].longitude, 0.005);
        assert_eq!(names[0].priority, AVENUE_PRIORITY);
    }
}
