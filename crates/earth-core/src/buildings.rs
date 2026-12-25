use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bytemuck::{Pod, Zeroable};
use earcut::Earcut;
use glam::{DVec2, DVec3};
use serde::Deserialize;

use crate::data_file::{DataError, open_layers, region_folders};
use crate::geodesy::{EnuFrame, Geodetic};
use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, encoding_problem, read_tile};

pub const UNKNOWN_HEIGHT_M: f64 = 3.0;
const FOUNDATION_M: f64 = 3.0;
const SHORTEST_WALL_M: f64 = 0.01;
const OUTLINE_TOLERANCE_M: f64 = 0.3;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Building {
    pub id: String,
    #[serde(rename = "height")]
    pub source_height_m: Option<f64>,
    #[serde(rename = "min_height")]
    pub clearance_m: Option<f64>,
    pub rings: Vec<Vec<LongitudeLatitude>>,
    #[serde(skip)]
    pub roof: Option<SurfaceColor>,
    #[serde(skip)]
    pub facade: Option<SurfaceColor>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(try_from = "String")]
pub struct SurfaceColor(pub [u8; 3]);

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct BuildingTile {
    pub buildings: Vec<Building>,
}

#[derive(Debug, Deserialize)]
struct BuildingColor {
    id: String,
    roof: Option<SurfaceColor>,
    facade: Option<SurfaceColor>,
}

#[derive(Debug, Default, Deserialize)]
struct ColorTile {
    buildings: Vec<BuildingColor>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ColorMetadata {
    #[serde(flatten)]
    pub area: BuildingMetadata,
    pub image_period: String,
    pub smallest_roof_m2: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BuildingMetadata {
    pub attribution: String,
    pub level: u8,
    pub encoding: String,
    pub bounds: [f64; 4],
}

pub struct BuildingStore {
    layers: Vec<(PathBuf, BuildingMetadata)>,
    colors: Vec<(PathBuf, ColorMetadata)>,
}

#[derive(Clone, Copy, Debug)]
pub struct BuildingDetail {
    pub smallest_box_m: f64,
    pub smallest_outline_m: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct BuildingVertex {
    pub position: [i16; 3],
    pub above_ground: i16,
    pub normal: [i8; 3],
    pub has_known_height: i8,
    pub color: [u8; 4],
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
}

#[derive(Clone, Copy)]
struct Look {
    ground: f64,
    has_known_height: bool,
    color: Option<SurfaceColor>,
}

struct MeshBuilder {
    frame: EnuFrame,
    earcut: Earcut<f64>,
    corners: Vec<Corner>,
    indices: Vec<u32>,
}

impl TryFrom<String> for SurfaceColor {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let value = text
            .strip_prefix('#')
            .filter(|digits| {
                digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
            })
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
            .ok_or_else(|| format!("cor inválida: {text}"))?;
        let [_, red, green, blue] = value.to_be_bytes();
        Ok(Self([red, green, blue]))
    }
}

impl BuildingMetadata {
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

impl BuildingStore {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        Ok(Self {
            layers: open_layers(
                region_folders(regions, "buildings")?,
                |metadata: &BuildingMetadata| encoding_problem(&metadata.encoding),
            )?,
            colors: open_layers(
                region_folders(regions, "building_colors")?,
                |metadata: &ColorMetadata| encoding_problem(&metadata.area.encoding),
            )?,
        })
    }

    pub fn metadata(&self) -> impl Iterator<Item = &BuildingMetadata> {
        self.layers.iter().map(|(_, metadata)| metadata)
    }

    pub fn color_metadata(&self) -> impl Iterator<Item = &ColorMetadata> {
        self.colors.iter().map(|(_, metadata)| metadata)
    }

    pub fn covers(&self, tile: TileId) -> bool {
        self.metadata().any(|metadata| metadata.touches(tile))
    }

    pub fn load(&self, tile: TileId) -> Result<BuildingTile, DataError> {
        let mut merged = BuildingTile::default();
        for (folder, metadata) in &self.layers {
            if metadata.touches(tile)
                && let Some(found) = read_tile::<BuildingTile>(folder, tile)?
            {
                merged.buildings.extend(found.buildings);
            }
        }
        self.paint(tile, &mut merged.buildings)?;
        Ok(merged)
    }

    fn paint(&self, tile: TileId, buildings: &mut [Building]) -> Result<(), DataError> {
        let mut found = HashMap::new();
        for (folder, metadata) in &self.colors {
            if metadata.area.touches(tile)
                && let Some(colors) = read_tile::<ColorTile>(folder, tile)?
            {
                found.extend(
                    colors
                        .buildings
                        .into_iter()
                        .map(|color| (color.id.clone(), color)),
                );
            }
        }
        for building in buildings {
            if let Some(color) = found.get(&building.id) {
                building.roof = color.roof;
                building.facade = color.facade;
            }
        }
        Ok(())
    }
}

impl BuildingDetail {
    pub const FULL: Self = Self {
        smallest_box_m: 0.0,
        smallest_outline_m: 0.0,
    };
}

impl BuildingMesh {
    pub fn build(
        tile: TileId,
        buildings: &[Building],
        detail: BuildingDetail,
        ground_m: impl Fn(f64, f64) -> f64,
    ) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let mut builder = MeshBuilder {
            frame,
            earcut: Earcut::new(),
            corners: Vec::new(),
            indices: Vec::new(),
        };
        for building in buildings {
            builder.add(building, detail, &ground_m);
        }
        let reach = builder
            .corners
            .iter()
            .fold(DVec3::ONE, |reach, corner| reach.max(corner.position.abs()));
        let quantize = |value: f64| (value.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16;
        let vertices = builder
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
            })
            .collect();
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
    fn add(
        &mut self,
        building: &Building,
        detail: BuildingDetail,
        ground_m: &impl Fn(f64, f64) -> f64,
    ) {
        let height = building.source_height_m.unwrap_or(UNKNOWN_HEIGHT_M);
        let rings: Vec<Vec<DVec2>> = building
            .rings
            .iter()
            .map(|ring| self.flatten(ring))
            .collect();
        let Some(outline) = rings.first().filter(|ring| ring.len() >= 3) else {
            return;
        };
        let (lowest, highest) = outline.iter().fold(
            (DVec2::INFINITY, DVec2::NEG_INFINITY),
            |(lowest, highest), point| (lowest.min(*point), highest.max(*point)),
        );
        let size = (height * lowest.distance(highest)).sqrt();
        if size < detail.smallest_box_m {
            return;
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
        let lowest_ground = grounds.iter().copied().fold(f64::INFINITY, f64::min);
        let ground = grounds.iter().sum::<f64>() / grounds.len() as f64;
        let bottom = match building.clearance_m.filter(|clearance| *clearance < height) {
            Some(clearance) => ground + clearance,
            None => lowest_ground - FOUNDATION_M,
        };
        let top = ground + height;
        let look = |color| Look {
            ground,
            has_known_height: building.source_height_m.is_some(),
            color,
        };
        for ring in &shape {
            self.add_walls(ring, [bottom, top], look(building.facade));
        }
        self.add_roof(&shape, top, look(building.roof));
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

    fn add_walls(&mut self, ring: &[DVec2], [bottom, top]: [f64; 2], look: Look) {
        for (index, start) in ring.iter().enumerate() {
            let end = ring[(index + 1) % ring.len()];
            let along = end - *start;
            if along.length() < SHORTEST_WALL_M {
                continue;
            }
            let normal = DVec2::new(along.y, -along.x).normalize().extend(0.0);
            let first = self.corners.len() as u32;
            for (point, height) in [(*start, bottom), (end, bottom), (end, top), (*start, top)] {
                self.corners.push(Corner {
                    position: point.extend(height),
                    above_ground: height - look.ground,
                    normal,
                    has_known_height: look.has_known_height,
                    color: look.color,
                });
            }
            self.indices
                .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
        }
    }

    fn add_roof(&mut self, rings: &[Vec<DVec2>], top: f64, look: Look) {
        let points: Vec<[f64; 2]> = rings
            .iter()
            .flatten()
            .map(|point| point.to_array())
            .collect();
        let holes: Vec<u32> = rings
            .iter()
            .scan(0, |count, ring| {
                *count += ring.len() as u32;
                Some(*count)
            })
            .take(rings.len() - 1)
            .collect();
        let mut triangles: Vec<u32> = Vec::new();
        self.earcut.earcut_slice(&points, &holes, &mut triangles);
        let first = self.corners.len() as u32;
        for [a, b, c] in triangles.as_chunks::<3>().0 {
            let [start, middle, end] =
                [a, b, c].map(|index| DVec2::from_array(points[*index as usize]));
            let is_counterclockwise = (middle - start).perp_dot(end - start) > 0.0;
            let (b, c) = if is_counterclockwise { (b, c) } else { (c, b) };
            self.indices.extend([a, b, c].map(|index| first + index));
        }
        self.corners.extend(points.iter().map(|point| Corner {
            position: DVec2::from_array(*point).extend(top),
            above_ground: top - look.ground,
            normal: DVec3::Z,
            has_known_height: look.has_known_height,
            color: look.color,
        }));
    }
}

fn enclosing_rectangle(outline: &[DVec2]) -> Vec<DVec2> {
    let around = |along: DVec2| {
        let across = along.perp();
        let start = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        let (low, high) = outline.iter().fold(start, |(low, high), point| {
            let turned = DVec2::new(point.dot(along), point.dot(across));
            (low.min(turned), high.max(turned))
        });
        let corner = |x: f64, y: f64| along * x + across * y;
        let sides = high - low;
        (
            sides.x * sides.y,
            vec![
                corner(low.x, low.y),
                corner(high.x, low.y),
                corner(high.x, high.y),
                corner(low.x, high.y),
            ],
        )
    };
    (0..outline.len())
        .filter_map(|index| (outline[(index + 1) % outline.len()] - outline[index]).try_normalize())
        .map(around)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or_else(|| outline.to_vec(), |(_, corners)| corners)
}

fn simplified(ring: &[DVec2]) -> Vec<DVec2> {
    let farthest = (0..ring.len())
        .max_by(|a, b| {
            let distance = |index: usize| ring[index].distance_squared(ring[0]);
            distance(*a).total_cmp(&distance(*b))
        })
        .unwrap_or(0);
    let mut kept = vec![ring[0]];
    keep_corners(&ring[..=farthest], &mut kept);
    let back: Vec<DVec2> = ring[farthest..].iter().chain(&ring[..1]).copied().collect();
    keep_corners(&back, &mut kept);
    kept.pop();
    if kept.len() < 3 { ring.to_vec() } else { kept }
}

fn keep_corners(line: &[DVec2], kept: &mut Vec<DVec2>) {
    let last = line.len() - 1;
    let (start, end) = (line[0], line[last]);
    let deviation = |point: DVec2| {
        let along = end - start;
        let position = (point - start).dot(along) / along.length_squared().max(1e-12);
        point.distance(start + along * position.clamp(0.0, 1.0))
    };
    let widest = (1..last)
        .map(|index| (index, deviation(line[index])))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, distance)| *distance > OUTLINE_TOLERANCE_M);
    match widest {
        Some((index, _)) => {
            keep_corners(&line[..=index], kept);
            keep_corners(&line[index..], kept);
        }
        None => kept.push(end),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};

    const COURTYARD: &str = r#"{"buildings":[{"id":"a","name":null,"kind":null,"height":20.0,"height_source":"measured","floors":null,"min_height":null,
        "rings":[[[-34.9,-8.12],[-34.8996,-8.12],[-34.8996,-8.1196],[-34.9,-8.1196],[-34.9,-8.12]],
                 [[-34.8999,-8.1199],[-34.8999,-8.1197],[-34.8997,-8.1197],[-34.8997,-8.1199],[-34.8999,-8.1199]]]}]}"#;

    fn courtyard() -> (TileId, BuildingTile) {
        (
            TileId::containing(14, -8.1198, -34.8998),
            serde_json::from_str(COURTYARD).unwrap(),
        )
    }

    fn position(mesh: &BuildingMesh, index: u32) -> DVec3 {
        let [x, y, z] = mesh.vertices[index as usize].position.map(f64::from);
        DVec3::new(x, y, z) / f64::from(i16::MAX) * mesh.reach
    }

    #[test]
    fn triangles_face_the_same_way_as_their_normals() {
        let (tile, content) = courtyard();
        let mesh = BuildingMesh::build(tile, &content.buildings, BuildingDetail::FULL, |_, _| 5.0);
        let mut roof_area = 0.0;
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|index| position(&mesh, index));
            let normal = mesh.vertices[triangle[0] as usize].normal.map(f64::from);
            let facing = (b - a).cross(c - a);
            assert!(facing.dot(DVec3::from_array(normal)) > 0.0);
            if normal[2] > 0.0 {
                roof_area += facing.length() / 2.0;
            }
        }
        let expected = 44.07 * 44.23 * 0.75;
        assert!((roof_area - expected).abs() < 15.0, "{roof_area}");
    }

    #[test]
    fn stands_on_the_ground_with_the_height_from_the_source() {
        let (tile, content) = courtyard();
        let mesh = BuildingMesh::build(tile, &content.buildings, BuildingDetail::FULL, |_, _| 5.0);
        let heights: Vec<f64> = (0..mesh.vertices.len() as u32)
            .map(|index| position(&mesh, index).z)
            .collect();
        let highest = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let lowest = heights.iter().copied().fold(f64::INFINITY, f64::min);
        assert!((highest - 25.0).abs() < 0.01);
        assert!((lowest - (5.0 - FOUNDATION_M)).abs() < 0.01);
        assert!(mesh.vertices.iter().all(|v| v.has_known_height == i8::MAX));
    }

    #[test]
    fn unknown_heights_are_marked_and_small_buildings_can_be_skipped() {
        let (tile, mut content) = courtyard();
        content.buildings[0].source_height_m = None;
        let mesh = BuildingMesh::build(tile, &content.buildings, BuildingDetail::FULL, |_, _| 0.0);
        assert!(mesh.vertices.iter().all(|v| v.has_known_height == 0));
        let only_large = BuildingDetail {
            smallest_box_m: 25.0,
            smallest_outline_m: 25.0,
        };
        let distant = BuildingMesh::build(tile, &content.buildings, only_large, |_, _| 0.0);
        assert!(distant.indices.is_empty());
    }

    #[test]
    fn distant_buildings_become_a_box_in_the_same_direction() {
        let turn = DVec2::from_angle(0.4);
        let l_shape = [
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 5.0),
            (8.0, 5.0),
            (8.0, 10.0),
            (0.0, 10.0),
        ];
        let outline = l_shape.map(|(x, y)| turn.rotate(DVec2::new(x, y)));
        let corners = enclosing_rectangle(&outline);
        let sides = [
            corners[0].distance(corners[1]),
            corners[1].distance(corners[2]),
        ];
        assert!((sides[0] * sides[1] - 200.0).abs() < 1e-6, "{sides:?}");
        assert!((corners[1] - corners[0]).perp_dot(corners[2] - corners[1]) > 0.0);
        let (tile, content) = courtyard();
        let boxes = BuildingDetail {
            smallest_box_m: 0.0,
            smallest_outline_m: 100.0,
        };
        let mesh = BuildingMesh::build(tile, &content.buildings, boxes, |_, _| 5.0);
        assert_eq!(mesh.indices.len(), 10 * 3);
    }

    #[test]
    fn outlines_lose_only_points_that_do_not_change_the_shape() {
        let ring = [
            (0.0, 0.0),
            (5.0, 0.1),
            (10.0, 0.0),
            (10.0, 5.0),
            (12.0, 8.0),
            (10.0, 10.0),
            (0.0, 10.0),
            (0.0, 4.0),
        ]
        .map(DVec2::from);
        let corners = simplified(&ring);
        let expected = [ring[0], ring[2], ring[3], ring[4], ring[5], ring[6]];
        assert_eq!(corners, expected);
    }

    #[test]
    fn reads_only_the_covered_tiles() {
        let folder = Folder::new();
        let (tile, content) = courtyard();
        folder.write(
            "recife/buildings/metadata.json",
            br#"{"attribution":"a","level":14,"encoding":"zlib-json","bounds":[-35.4,-8.6,-34.7,-7.5]}"#,
        );
        folder.write(
            &format!("recife/buildings/{}/{}.bin", tile.x, tile.y),
            &deflate(COURTYARD.as_bytes()),
        );
        let store = BuildingStore::open(&folder.0).unwrap();
        assert!(store.covers(tile));
        assert!(!store.covers(TileId::containing(14, 0.0, 0.0)));
        assert_eq!(store.load(tile).unwrap(), content);
        let empty = store.load(tile.neighbor(1, 0).unwrap()).unwrap();
        assert_eq!(empty, BuildingTile::default());
    }

    #[test]
    fn colors_are_joined_by_id_and_missing_ones_stay_unmarked() {
        let folder = Folder::new();
        let (tile, _) = courtyard();
        let name = format!("{}/{}.bin", tile.x, tile.y);
        let metadata = br#"{"attribution":"a","level":14,"encoding":"zlib-json","bounds":[-35.4,-8.6,-34.7,-7.5],"image_period":"2025","smallest_roof_m2":150.0}"#;
        folder.write("recife/buildings/metadata.json", metadata);
        folder.write("recife/building_colors/metadata.json", metadata);
        folder.write(
            &format!("recife/buildings/{name}"),
            &deflate(COURTYARD.as_bytes()),
        );
        let store = BuildingStore::open(&folder.0).unwrap();
        assert_eq!(store.load(tile).unwrap().buildings[0].roof, None);
        folder.write(
            &format!("recife/building_colors/{name}"),
            &deflate(
                br##"{"buildings":[{"id":"a","roof":"#C86432"},{"id":"b","roof":"#000000"}]}"##,
            ),
        );
        let buildings = store.load(tile).unwrap().buildings;
        assert_eq!(buildings[0].roof, Some(SurfaceColor([200, 100, 50])));
        assert_eq!(buildings[0].facade, None);
        let boxes = BuildingDetail {
            smallest_box_m: 0.0,
            smallest_outline_m: 100.0,
        };
        for detail in [BuildingDetail::FULL, boxes] {
            let mesh = BuildingMesh::build(tile, &buildings, detail, |_, _| 0.0);
            for vertex in &mesh.vertices {
                let is_roof = vertex.normal[2] > 0;
                let expected = if is_roof { [200, 100, 50, 255] } else { [0; 4] };
                assert_eq!(vertex.color, expected);
            }
        }
    }

    #[test]
    fn rejects_malformed_colors() {
        for text in ["C86432", "#C864", "#GGGGGG", "#+12345"] {
            assert!(SurfaceColor::try_from(text.to_owned()).is_err(), "{text}");
        }
        assert_eq!(size_of::<BuildingVertex>(), 16);
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_boa_viagem_has_tall_buildings() {
        let store = BuildingStore::open(&real_data().join("regions")).unwrap();
        let tile = TileId::containing(14, -8.12, -34.899);
        let content = store.load(tile).unwrap();
        let mesh = BuildingMesh::build(tile, &content.buildings, BuildingDetail::FULL, |_, _| 0.0);
        assert!(content.buildings.len() > 500);
        assert!((80.0..200.0).contains(&mesh.reach.z), "{}", mesh.reach.z);
        assert!(mesh.reach.truncate().max_element() < 2_000.0);
    }
}
