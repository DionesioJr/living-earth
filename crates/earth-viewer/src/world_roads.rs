mod furniture;
mod town;

use std::path::Path;
use std::sync::Arc;

use earth_core::data_file::DataError;
use earth_core::geodesy::Geodetic;
use earth_core::streets::{StreetMesh, tile_frame};
use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;
use earth_core::vector_tiles::{StreetClass, StreetStore};
use earth_core::world_streets::{
    LineLayer, NEAR_LEVEL, RoadEdge, WorldStreetStore, is_inside, outside_of,
};
use glam::{DVec3, Vec3};

use crate::layers::city_details::CityDetailsBlock;
use crate::layers::streets::StreetRibbons;
use crate::layers::world_roads::{RoadLines, RoadSegment};
use crate::names::NamedPoint;
use crate::renderer::Gpu;
use crate::streets::street_names;
use crate::tile_stream::{TileSource, TileStream};

const NEAR_REACHES_M: [f64; 2] = [4_000.0, 9_000.0];
const MID_REACHES_M: [f64; 1] = [420_000.0];
const FAR_REACHES_M: [f64; 1] = [4.0e7];
const MID_LOADED_AT_M: std::ops::Range<f64> = 300.0..340_000.0;
const MID_SEEN_AT_M: std::ops::Range<f64> = 690.0..321_000.0;
const TOWN_SEEN_AT_M: std::ops::Range<f64> = 690.0..26_000.0;
const FAR_LOADED_ABOVE_M: f64 = 90_000.0;
const FAR_SEEN_ABOVE_M: f64 = 149_000.0;
const DEGREE_M: f64 = 111_320.0;

type Bounds = Arc<[[f64; 4]]>;

pub struct NearRoads {
    store: Option<Arc<WorldStreetStore>>,
    regions: Bounds,
}

pub struct NearBlock {
    pub ribbons: Option<StreetRibbons>,
    pub furniture: Option<CityDetailsBlock>,
    pub names: Vec<NamedPoint>,
}

pub struct LineRoads {
    store: Option<Arc<WorldStreetStore>>,
    layer: LineLayer,
}

impl TileSource for NearRoads {
    type Block = NearBlock;

    fn reaches_m(&self) -> &'static [f64] {
        &NEAR_REACHES_M
    }

    fn covers(&self, _: TileId) -> bool {
        self.store.is_some()
    }

    fn level(&self) -> u8 {
        NEAR_LEVEL
    }

    fn radius_m(&self) -> f64 {
        3_000.0
    }

    fn bytes(block: &NearBlock) -> u64 {
        block.ribbons.as_ref().map_or(0, StreetRibbons::bytes)
            + block.furniture.as_ref().map_or(0, CityDetailsBlock::bytes)
    }

    fn load(
        &self,
        tile: TileId,
        detail: usize,
        gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<NearBlock>, DataError> {
        let Some(store) = &self.store else {
            return Ok(None);
        };
        let streets = outside_of(store.roads(tile)?, &self.regions);
        if streets.is_empty() {
            return Ok(None);
        }
        let is_close = detail == 0;
        let lowest = if is_close {
            StreetClass::Path
        } else {
            StreetClass::TertiaryLink
        };
        let mesh = StreetMesh::build(tile, &streets, lowest.draw_order(), ground_m);
        let furniture = if is_close {
            let mut found = store.furniture(tile)?;
            found.retain(|item| !is_inside(&self.regions, item.point));
            CityDetailsBlock::upload(
                gpu,
                furniture::mesh(&tile_frame(tile), &streets, &found, ground_m),
            )
        } else {
            None
        };
        Ok(Some(NearBlock {
            ribbons: StreetRibbons::upload(gpu, &mesh),
            furniture,
            names: if is_close {
                let mut names = street_names(&streets);
                names.retain(|name| name.text.chars().all(is_drawable));
                names
            } else {
                Vec::new()
            },
        }))
    }
}

impl TileSource for LineRoads {
    type Block = RoadLines;

    fn reaches_m(&self) -> &'static [f64] {
        match self.layer {
            LineLayer::Mid => &MID_REACHES_M,
            LineLayer::Far => &FAR_REACHES_M,
        }
    }

    fn covers(&self, _: TileId) -> bool {
        self.store.is_some()
    }

    fn level(&self) -> u8 {
        self.layer.level()
    }

    fn radius_m(&self) -> f64 {
        TileId::new(self.layer.level(), 0, 0).bounds().size * DEGREE_M
    }

    fn bytes(block: &RoadLines) -> u64 {
        block.bytes()
    }

    fn load(
        &self,
        tile: TileId,
        _: usize,
        gpu: &Gpu,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> Result<Option<RoadLines>, DataError> {
        let Some(store) = &self.store else {
            return Ok(None);
        };
        let edges = store.lines(self.layer, tile)?;
        let center = tile_frame(tile).origin;
        let segments: Vec<RoadSegment> = edges
            .iter()
            .map(|edge| self.segment(edge, center, ground_m))
            .collect();
        Ok(RoadLines::upload(gpu, center, &segments))
    }
}

impl LineRoads {
    fn segment(
        &self,
        edge: &RoadEdge,
        center: DVec3,
        ground_m: &dyn Fn(f64, f64) -> f64,
    ) -> RoadSegment {
        let [start, end] = edge.ends.map(|[longitude, latitude]| {
            let place = Geodetic::new(latitude, longitude, 0.0).to_ecef();
            let height = ground_m(latitude, longitude).max(0.0) as f32;
            ((place - center).as_vec3(), height)
        });
        let (start, start_height): (Vec3, f32) = start;
        let (end, end_height) = end;
        RoadSegment {
            start,
            start_height,
            end,
            end_height,
            kind: RoadSegment::kind_of(edge.rank, self.layer == LineLayer::Far),
        }
    }
}

fn is_drawable(letter: char) -> bool {
    letter < '\u{530}' || ('\u{1e00}'..='\u{27bf}').contains(&letter)
}

pub struct WorldRoads {
    near: TileStream<NearRoads>,
    town: TileStream<town::TownRoads>,
    mid: TileStream<LineRoads>,
    far: TileStream<LineRoads>,
    attribution: Option<String>,
    height_m: f64,
}

impl WorldRoads {
    pub fn open(
        data: &Path,
        regional: &StreetStore,
        terrain: &Arc<TerrainStore>,
    ) -> Result<Self, DataError> {
        let folder = std::env::var_os("EARTH_WORLD_STREETS")
            .map_or_else(|| data.join("streets"), Into::into);
        let store = WorldStreetStore::open(&folder)?.map(Arc::new);
        let regions: Bounds = regional
            .metadata()
            .filter_map(|metadata| metadata.bounds)
            .collect();
        let lines = |layer| {
            TileStream::start(
                LineRoads {
                    store: store.clone(),
                    layer,
                },
                terrain.clone(),
            )
        };
        let town = town::TownRoads {
            store: store.clone(),
            regions: regions.clone(),
        };
        Ok(Self {
            mid: lines(LineLayer::Mid),
            far: lines(LineLayer::Far),
            attribution: store
                .as_ref()
                .map(|store| store.metadata.attribution.clone()),
            near: TileStream::start(NearRoads { store, regions }, terrain.clone()),
            town: TileStream::start(town, terrain.clone()),
            height_m: 0.0,
        })
    }

    pub fn update(
        &mut self,
        gpu: &Gpu,
        eye: DVec3,
        frustum_normals: &[DVec3; 5],
        reach_scale: f64,
        reductions: u32,
        shows: bool,
    ) {
        self.height_m = Geodetic::from_ecef(eye).height_m;
        let shows_mid = shows && MID_LOADED_AT_M.contains(&self.height_m);
        let shows_far = shows && self.height_m > FAR_LOADED_ABOVE_M;
        self.near
            .update(gpu, eye, frustum_normals, reach_scale, reductions, shows);
        let shows_town = shows && TOWN_SEEN_AT_M.contains(&self.height_m);
        self.town
            .update(gpu, eye, frustum_normals, 1.0, reductions, shows_town);
        self.mid
            .update(gpu, eye, frustum_normals, 1.0, reductions, shows_mid);
        self.far
            .update(gpu, eye, frustum_normals, 1.0, reductions, shows_far);
    }

    pub fn ribbons(&self) -> impl Iterator<Item = &StreetRibbons> {
        self.near.drawn().filter_map(|block| block.ribbons.as_ref())
    }

    pub fn furniture(&self) -> impl Iterator<Item = &CityDetailsBlock> {
        self.near
            .drawn()
            .filter_map(|block| block.furniture.as_ref())
    }

    pub fn lines(&self) -> impl Iterator<Item = &RoadLines> {
        let shows_mid = MID_SEEN_AT_M.contains(&self.height_m);
        let shows_far = self.height_m > FAR_SEEN_ABOVE_M;
        self.town
            .drawn()
            .chain(self.mid.drawn().filter(move |_| shows_mid))
            .chain(self.far.drawn().filter(move |_| shows_far))
    }

    pub fn names(&self) -> impl Iterator<Item = &NamedPoint> {
        self.near.drawn().flat_map(|block| &block.names)
    }

    pub fn attribution(&self) -> Option<&str> {
        self.attribution
            .as_deref()
            .filter(|_| self.lines().next().is_some() || self.near.drawn().next().is_some())
    }

    pub fn pending(&self) -> usize {
        self.near.pending() + self.town.pending() + self.mid.pending() + self.far.pending()
    }

    pub fn loaded_count(&self) -> usize {
        self.near.loaded_count()
            + self.town.loaded_count()
            + self.mid.loaded_count()
            + self.far.loaded_count()
    }

    pub fn problem(&self) -> Option<&String> {
        self.near
            .problem()
            .or(self.town.problem())
            .or(self.mid.problem())
            .or(self.far.problem())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_names_the_text_can_draw_are_shown() {
        let drawn = |name: &str| name.chars().all(is_drawable);
        assert!(drawn("Avenue des Champs-Élysées"));
        assert!(drawn("Đường Lê Lợi"));
        assert!(drawn("Тверская улица"));
        assert!(!drawn("कान्ति पथ"));
        assert!(!drawn("شارع التحرير"));
        assert!(!drawn("中央通り"));
    }
}
