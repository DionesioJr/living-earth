use std::path::{Path, PathBuf};

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use serde::Deserialize;

use crate::data_file::{DataError, inflate_exact, open_layers, read_optional, region_folders};
use crate::geodesy::{Geodetic, SEMI_MAJOR_AXIS_M};
use crate::tile::TileId;

pub const UNKNOWN_TREE_HEIGHT_M: f64 = 5.0;
pub const TALLEST_TREE_M: f64 = 64.0;
pub const WIDEST_CROWN_RADIUS_M: f64 = 32.0;
const GRID_CELLS: usize = 256;
const GRID_BYTES: usize = GRID_CELLS * GRID_CELLS;
const PLANES: [&str; 3] = ["kind", "height_m", "height_source"];
const TREE: u8 = 1;
const MANGROVE: u8 = 2;
const UNKNOWN_HEIGHT: u8 = 255;
const JITTER_CELLS: f64 = 0.25;
const HEIGHT_SHUFFLE_M: f64 = 4.0;
const SLOPE_CELLS: f64 = 2.0;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HeightOrigin {
    Model,
    Unknown,
}

#[derive(Clone, Debug, Deserialize)]
pub struct VegetationMetadata {
    pub attribution: String,
    pub level: u8,
    pub encoding: String,
    pub tile_cells: usize,
    pub planes: Vec<String>,
    pub height_origin: HeightOrigin,
    pub bounds: [f64; 4],
}

pub struct VegetationStore {
    layers: Vec<(PathBuf, VegetationMetadata)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VegetationGrid {
    kinds: Vec<u8>,
    heights: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
pub struct VegetationDetail {
    pub spacing_cells: f64,
    pub smallest_crown_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub column: f64,
    pub row: f64,
    pub source_height_m: Option<f64>,
    pub crown_radius_m: f64,
    pub is_mangrove: bool,
    pub variation: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TreeInstance {
    pub position: [i16; 3],
    pub turn: i16,
    pub height: u8,
    pub crown_radius: u8,
    pub is_mangrove: u8,
    pub variation: u8,
    pub ground_slope: [i8; 2],
    pub unused: [i8; 2],
}

pub struct TreeBlock {
    pub center: DVec3,
    pub axes: [DVec3; 3],
    pub reach: DVec3,
    pub trees: Vec<TreeInstance>,
}

impl VegetationMetadata {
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

    fn problem(&self) -> Option<String> {
        if self.encoding != "zlib-u8" {
            return Some(format!("codificação desconhecida: {}", self.encoding));
        }
        if self.tile_cells != GRID_CELLS || self.planes != PLANES {
            return Some("grade de vegetação em formato desconhecido".to_owned());
        }
        None
    }
}

impl VegetationStore {
    pub fn open(regions: &Path) -> Result<Self, DataError> {
        Ok(Self {
            layers: open_layers(
                region_folders(regions, "vegetation")?,
                VegetationMetadata::problem,
            )?,
        })
    }

    pub fn metadata(&self) -> impl Iterator<Item = &VegetationMetadata> {
        self.layers.iter().map(|(_, metadata)| metadata)
    }

    pub fn covers(&self, tile: TileId) -> bool {
        self.metadata().any(|metadata| metadata.touches(tile))
    }

    pub fn load(&self, tile: TileId) -> Result<Option<VegetationGrid>, DataError> {
        for (folder, metadata) in &self.layers {
            if !metadata.touches(tile) {
                continue;
            }
            let path = folder
                .join(tile.x.to_string())
                .join(format!("{}.bin", tile.y));
            let Some(compressed) = read_optional(&path)? else {
                continue;
            };
            let mut kinds = inflate_exact(&compressed, GRID_BYTES * PLANES.len())
                .map_err(|detail| DataError::InvalidContent { path, detail })?;
            kinds.truncate(GRID_BYTES * 2);
            let heights = kinds.split_off(GRID_BYTES);
            return Ok(Some(VegetationGrid { kinds, heights }));
        }
        Ok(None)
    }
}

impl VegetationGrid {
    pub fn plant(&self, tile: TileId, detail: VegetationDetail) -> Vec<Tree> {
        let mut candidates: Vec<(f64, usize)> = (0..GRID_BYTES)
            .filter(|cell| self.has_tree(*cell))
            .map(|cell| {
                let shuffle = chance(tile, cell, 0) * HEIGHT_SHUFFLE_M;
                (f64::from(self.heights[cell]) + shuffle, cell)
            })
            .collect();
        candidates.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let reach = disc(detail.spacing_cells);
        let bounds = tile.bounds();
        let cell_height_m = bounds.size.to_radians() * SEMI_MAJOR_AXIS_M / GRID_CELLS as f64;
        let cell_area_m2 = cell_height_m * cell_height_m * bounds.latitude(0.5).to_radians().cos();
        let mut is_taken = vec![false; GRID_BYTES];
        let mut trees = Vec::new();
        for (_, cell) in candidates {
            if is_taken[cell] {
                continue;
            }
            let (column, row) = ((cell % GRID_CELLS) as i32, (cell / GRID_CELLS) as i32);
            let mut claimed = 0;
            for (east, south) in &reach {
                let (x, y) = (column + east, row + south);
                let inside = 0..GRID_CELLS as i32;
                if !inside.contains(&x) || !inside.contains(&y) {
                    continue;
                }
                let near = y as usize * GRID_CELLS + x as usize;
                if self.has_tree(near) && !is_taken[near] {
                    is_taken[near] = true;
                    claimed += 1;
                }
            }
            let crown_radius_m = (f64::from(claimed) * cell_area_m2 / std::f64::consts::PI).sqrt();
            if crown_radius_m < detail.smallest_crown_m {
                continue;
            }
            let jitter = |salt| (chance(tile, cell, salt) * 2.0 - 1.0) * JITTER_CELLS;
            let height = self.heights[cell];
            trees.push(Tree {
                column: f64::from(column) + 0.5 + jitter(1),
                row: f64::from(row) + 0.5 + jitter(2),
                source_height_m: (height != UNKNOWN_HEIGHT).then_some(f64::from(height)),
                crown_radius_m,
                is_mangrove: self.kinds[cell] == MANGROVE,
                variation: chance(tile, cell, 3),
            });
        }
        trees
    }

    fn has_tree(&self, cell: usize) -> bool {
        matches!(self.kinds[cell], TREE | MANGROVE)
    }
}

impl TreeBlock {
    pub fn build(tile: TileId, trees: &[Tree], ground_m: impl Fn(f64, f64) -> f64) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let on_ground = |column: f64, row: f64| {
            let latitude = bounds.latitude(row / GRID_CELLS as f64);
            let longitude = bounds.longitude(column / GRID_CELLS as f64);
            let on_ellipsoid = Geodetic::new(latitude, longitude, 0.0).to_ecef();
            let position = frame.from_ecef(on_ellipsoid);
            position.with_z(ground_m(latitude, longitude))
        };
        let positions: Vec<DVec3> = trees
            .iter()
            .map(|tree| on_ground(tree.column, tree.row))
            .collect();
        let reach = positions
            .iter()
            .fold(DVec3::ONE, |reach, position| reach.max(position.abs()));
        let trees = trees
            .iter()
            .zip(&positions)
            .map(|(tree, position)| {
                let toward_center = |place: f64| {
                    if place < GRID_CELLS as f64 / 2.0 {
                        SLOPE_CELLS
                    } else {
                        -SLOPE_CELLS
                    }
                };
                let to_side =
                    on_ground(tree.column + toward_center(tree.column), tree.row) - *position;
                let to_front =
                    on_ground(tree.column, tree.row + toward_center(tree.row)) - *position;
                TreeInstance {
                    position: (*position / reach).to_array().map(signed_fraction),
                    turn: signed_fraction(tree.variation * 2.0 - 1.0),
                    height: fraction(
                        tree.source_height_m.unwrap_or(UNKNOWN_TREE_HEIGHT_M) / TALLEST_TREE_M,
                    ),
                    crown_radius: fraction(tree.crown_radius_m / WIDEST_CROWN_RADIUS_M),
                    is_mangrove: fraction(f64::from(u8::from(tree.is_mangrove))),
                    variation: fraction(tree.variation),
                    ground_slope: [to_side.z / to_side.x, to_front.z / to_front.y]
                        .map(|slope| (slope.clamp(-1.0, 1.0) * f64::from(i8::MAX)).round() as i8),
                    unused: [0; 2],
                }
            })
            .collect();
        Self {
            center: frame.origin,
            axes: [frame.east, frame.north, frame.up],
            reach,
            trees,
        }
    }
}

fn signed_fraction(value: f64) -> i16 {
    (value.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16
}

fn fraction(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * f64::from(u8::MAX)).round() as u8
}

fn disc(radius: f64) -> Vec<(i32, i32)> {
    let limit = radius.ceil() as i32;
    (-limit..=limit)
        .flat_map(|south| (-limit..=limit).map(move |east| (east, south)))
        .filter(|(east, south)| f64::from(*east).hypot(f64::from(*south)) < radius)
        .collect()
}

fn chance(tile: TileId, cell: usize, salt: u64) -> f64 {
    let place = u64::from(tile.x) << 40 ^ u64::from(tile.y) << 20 ^ (cell as u64) << 2 ^ salt;
    let mut mixed = place.wrapping_add(0x9E37_79B9_7F4A_7C15);
    mixed = (mixed ^ mixed >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    (mixed ^ mixed >> 31) as f64 / u64::MAX as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_file::tests::{Folder, deflate, real_data};

    const FULL: VegetationDetail = VegetationDetail {
        spacing_cells: 2.0,
        smallest_crown_m: 0.0,
    };
    const METADATA: &[u8] =
        br#"{"attribution":"a","level":14,"encoding":"zlib-u8","tile_cells":256,
        "planes":["kind","height_m","height_source"],"height_origin":"model","bounds":[-35.4,-8.6,-34.7,-7.5]}"#;

    fn tile() -> TileId {
        TileId::containing(14, -8.1, -34.9)
    }

    fn grid(cells: &[(usize, usize, u8, u8)]) -> VegetationGrid {
        let mut grid = VegetationGrid {
            kinds: vec![0; GRID_BYTES],
            heights: vec![0; GRID_BYTES],
        };
        for (column, row, kind, height) in cells {
            grid.kinds[row * GRID_CELLS + column] = *kind;
            grid.heights[row * GRID_CELLS + column] = *height;
        }
        grid
    }

    fn forest() -> VegetationGrid {
        VegetationGrid {
            kinds: vec![TREE; GRID_BYTES],
            heights: vec![12; GRID_BYTES],
        }
    }

    #[test]
    fn every_isolated_canopy_gets_one_tree_with_its_height() {
        let trees =
            grid(&[(10, 20, TREE, 9), (100, 50, MANGROVE, 7), (30, 30, 3, 0)]).plant(tile(), FULL);
        assert_eq!(trees.len(), 2);
        assert_eq!(trees[0].source_height_m, Some(9.0));
        assert!((trees[0].column - 10.5).abs() <= JITTER_CELLS);
        assert!((trees[0].row - 20.5).abs() <= JITTER_CELLS);
        assert!(!trees[0].is_mangrove && trees[1].is_mangrove);
    }

    #[test]
    fn a_missing_height_is_not_taken_as_a_real_one() {
        let trees = grid(&[(10, 20, TREE, UNKNOWN_HEIGHT)]).plant(tile(), FULL);
        assert_eq!(trees[0].source_height_m, None);
        let block = TreeBlock::build(tile(), &trees, |_, _| 0.0);
        let height = f64::from(block.trees[0].height) / 255.0 * TALLEST_TREE_M;
        assert!((height - UNKNOWN_TREE_HEIGHT_M).abs() < 0.2);
    }

    #[test]
    fn positions_repeat_and_keep_their_distance() {
        let trees = forest().plant(tile(), FULL);
        assert_eq!(trees, forest().plant(tile(), FULL));
        assert!((8_000..18_000).contains(&trees.len()), "{}", trees.len());
        let closest = FULL.spacing_cells - 2.0 * JITTER_CELLS * std::f64::consts::SQRT_2;
        for (index, tree) in trees.iter().enumerate().step_by(97) {
            for other in trees.iter().skip(index + 1) {
                let distance = (tree.column - other.column).hypot(tree.row - other.row);
                assert!(distance >= closest);
            }
        }
    }

    #[test]
    fn distant_forests_have_fewer_trees_over_the_same_area() {
        let area = |detail| {
            let trees = forest().plant(tile(), detail);
            let covered: f64 = trees.iter().map(|tree| tree.crown_radius_m.powi(2)).sum();
            (trees.len(), covered)
        };
        let (near_count, near_area) = area(FULL);
        let (far_count, far_area) = area(VegetationDetail {
            spacing_cells: 7.0,
            smallest_crown_m: 0.0,
        });
        assert!(far_count * 8 < near_count);
        assert!((near_area / far_area - 1.0).abs() < 1e-6);
    }

    #[test]
    fn small_crowns_are_skipped_when_asked() {
        let lonely = grid(&[(10, 20, TREE, 9)]);
        let distant = VegetationDetail {
            spacing_cells: 7.0,
            smallest_crown_m: 4.0,
        };
        assert!(lonely.plant(tile(), distant).is_empty());
    }

    #[test]
    fn trees_stand_on_the_ground_inside_the_tile() {
        let trees = forest().plant(tile(), FULL);
        let block = TreeBlock::build(tile(), &trees, |_, _| 42.0);
        assert!((block.reach.z - 42.0).abs() < 1e-9);
        assert!(block.reach.truncate().max_element() < 640.0);
        assert!(block.trees.iter().all(|tree| tree.position[2] == i16::MAX));
    }

    #[test]
    fn crowns_follow_the_slope_of_the_ground() {
        let trees = grid(&[(10, 20, TREE, 9), (200, 220, TREE, 9)]).plant(tile(), FULL);
        let metres_per_degree = SEMI_MAJOR_AXIS_M.to_radians();
        let block = TreeBlock::build(tile(), &trees, |latitude, _| {
            (latitude + 8.2) * metres_per_degree * 0.5
        });
        for tree in &block.trees {
            assert!(tree.ground_slope[0].abs() <= 1);
            assert!((62..=66).contains(&tree.ground_slope[1]));
        }
    }

    #[test]
    fn reads_only_the_covered_tiles_and_rejects_bad_content() {
        let folder = Folder::new();
        folder.write("recife/vegetation/metadata.json", METADATA);
        let name = |tile: TileId| format!("recife/vegetation/{}/{}.bin", tile.x, tile.y);
        let mut raw = vec![0; GRID_BYTES * 3];
        raw[5] = TREE;
        raw[GRID_BYTES + 5] = 8;
        folder.write(&name(tile()), &deflate(&raw));
        let store = VegetationStore::open(&folder.0).unwrap();
        assert!(store.covers(tile()));
        assert!(!store.covers(TileId::containing(14, 0.0, 0.0)));
        assert_eq!(store.load(tile()).unwrap(), Some(grid(&[(5, 0, TREE, 8)])));
        let next = tile().neighbor(1, 0).unwrap();
        assert_eq!(store.load(next).unwrap(), None);
        folder.write(&name(next), &deflate(&[1, 2, 3]));
        assert!(matches!(
            store.load(next),
            Err(DataError::InvalidContent { .. })
        ));
    }

    #[test]
    fn rejects_an_unknown_format() {
        let folder = Folder::new();
        let other = String::from_utf8_lossy(METADATA).replace("256", "128");
        folder.write("recife/vegetation/metadata.json", other.as_bytes());
        assert!(matches!(
            VegetationStore::open(&folder.0),
            Err(DataError::InvalidMetadata { .. })
        ));
    }

    #[test]
    #[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
    fn real_mangrove_and_forest_have_trees() {
        let store = VegetationStore::open(&real_data().join("regions")).unwrap();
        for (latitude, longitude, expects_mangrove) in
            [(-8.101, -34.897, true), (-8.003, -34.949, false)]
        {
            let tile = TileId::containing(14, latitude, longitude);
            let trees = store.load(tile).unwrap().unwrap().plant(tile, FULL);
            let mangroves = trees.iter().filter(|tree| tree.is_mangrove).count();
            assert!(trees.len() > 3_000, "{}", trees.len());
            assert_eq!(mangroves * 2 > trees.len(), expects_mangrove);
        }
    }
}
