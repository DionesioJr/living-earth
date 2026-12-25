use std::path::{Path, PathBuf};

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use serde::Deserialize;

use crate::data_file::{DataError, open_layers, region_folders};
use crate::geodesy::Geodetic;
use crate::tile::TileId;
use crate::vector_tiles::{encoding_problem, read_tile};

pub const SURFACE_CODES: f64 = 8.0;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AirportSurface {
    Unpaved = 0,
    Apron = 1,
    Taxiway = 2,
    Runway = 3,
    Yellow = 4,
    White = 5,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AirportArea {
    pub kind: AirportSurface,
    pub triangles: Vec<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct AirportTile {
    pub areas: Vec<AirportArea>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AirportMetadata {
    pub attribution: String,
    pub level: u8,
    pub encoding: String,
    pub bounds: [f64; 4],
}

pub struct AirportStore {
    layers: Vec<(PathBuf, AirportMetadata)>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct AirportVertex {
    pub position: [i16; 3],
    pub surface: i16,
}

pub struct AirportMesh {
    pub center: DVec3,
    pub axes: [DVec3; 3],
    pub reach: DVec3,
    pub vertices: Vec<AirportVertex>,
}

impl AirportSurface {
    pub fn is_painted(self) -> bool {
        matches!(self, Self::Yellow | Self::White)
    }
}

impl AirportMetadata {
    pub fn contains(&self, latitude: f64, longitude: f64) -> bool {
        let [west, south, east, north] = self.bounds;
        (west..=east).contains(&longitude) && (south..=north).contains(&latitude)
    }

    fn touches(&self, tile: TileId) -> bool {
        let [west, south, east, north] = self.bounds;
        let area = tile.bounds();
        tile.level == self.level
            && west < area.east()
            && area.west < east
            && south < area.north
            && area.south() < north
    }
}

impl AirportStore {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        Ok(Self {
            layers: open_layers(
                region_folders(regions, "airports")?,
                |metadata: &AirportMetadata| encoding_problem(&metadata.encoding),
            )?,
        })
    }

    pub fn metadata(&self) -> impl Iterator<Item = &AirportMetadata> {
        self.layers.iter().map(|(_, metadata)| metadata)
    }

    pub fn covers(&self, tile: TileId) -> bool {
        self.layers.iter().any(|(folder, metadata)| {
            metadata.touches(tile) && folder.join(format!("{}/{}.bin", tile.x, tile.y)).is_file()
        })
    }

    pub fn load(&self, tile: TileId) -> Result<AirportTile, DataError> {
        let mut merged = AirportTile::default();
        for (folder, metadata) in &self.layers {
            if metadata.touches(tile)
                && let Some(found) = read_tile::<AirportTile>(folder, tile)?
            {
                merged.areas.extend(found.areas);
            }
        }
        Ok(merged)
    }
}

impl AirportMesh {
    pub fn build(
        tile: TileId,
        areas: &[AirportArea],
        shows_paint: bool,
        ground_m: impl Fn(f64, f64) -> f64,
    ) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let corners: Vec<(DVec3, AirportSurface)> = areas
            .iter()
            .filter(|area| shows_paint || !area.kind.is_painted())
            .flat_map(|area| {
                area.triangles
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|point| (*point, area.kind))
            })
            .map(|([longitude, latitude], kind)| {
                let flat = Geodetic::new(latitude, longitude, 0.0).to_ecef();
                let place = frame.from_ecef(flat).truncate();
                (place.extend(ground_m(latitude, longitude)), kind)
            })
            .collect();
        let reach = corners
            .iter()
            .fold(DVec3::ONE, |reach, (position, _)| reach.max(position.abs()));
        let quantize = |value: f64| (value.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16;
        Self {
            center: frame.origin,
            axes: [frame.east, frame.north, frame.up],
            reach,
            vertices: corners
                .iter()
                .map(|(position, kind)| AirportVertex {
                    position: (*position / reach).to_array().map(quantize),
                    surface: quantize(f64::from(*kind as u8) / SURFACE_CODES),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};

    const CONTENT: &str = r#"{"areas":[
        {"kind":"runway","triangles":[-34.92,-8.12,-34.9201,-8.1201,-34.9199,-8.1201]},
        {"kind":"white","triangles":[-34.92,-8.12,-34.92001,-8.12001,-34.91999,-8.12001]}]}"#;

    #[test]
    fn reads_and_drapes_the_runway_on_the_ground() {
        let folder = Folder::new();
        let tile = TileId::containing(14, -8.12, -34.92);
        folder.write(
            "recife/airports/metadata.json",
            br#"{"attribution":"a","level":14,"encoding":"zlib-json","bounds":[-35.4,-8.6,-34.7,-7.5]}"#,
        );
        folder.write(
            &format!("recife/airports/{}/{}.bin", tile.x, tile.y),
            &deflate(CONTENT.as_bytes()),
        );
        let store = AirportStore::open(&folder.0).unwrap();
        assert!(store.covers(tile));
        assert!(!store.covers(tile.neighbor(1, 0).unwrap()));
        let content = store.load(tile).unwrap();
        let ground = |latitude: f64, _: f64| (latitude + 8.13) * 1_000.0;
        let mesh = AirportMesh::build(tile, &content.areas, true, ground);
        assert_eq!(mesh.vertices.len(), 6);
        let height = f64::from(mesh.vertices[0].position[2]) / f64::from(i16::MAX) * mesh.reach.z;
        assert!((height - 10.0).abs() < 0.01, "{height}");
        let codes: Vec<f64> = [0, 3]
            .map(|index| f64::from(mesh.vertices[index].surface) / f64::from(i16::MAX))
            .map(|value| (value * SURFACE_CODES).round())
            .to_vec();
        assert_eq!(codes, [3.0, 5.0]);
        let distant = AirportMesh::build(tile, &content.areas, false, ground);
        assert_eq!(distant.vertices.len(), 3);
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_recife_and_noronha_have_runways() {
        let store = AirportStore::open(&real_data().join("regions")).unwrap();
        for (latitude, longitude) in [(-8.1264, -34.9236), (-3.8549, -32.4233)] {
            let tile = TileId::containing(14, latitude, longitude);
            let around = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)];
            let has_runway = around
                .iter()
                .filter_map(|(east, south)| tile.neighbor(*east, *south))
                .flat_map(|tile| store.load(tile).unwrap().areas)
                .any(|area| area.kind == AirportSurface::Runway);
            assert!(has_runway, "{latitude}, {longitude}");
        }
    }
}
