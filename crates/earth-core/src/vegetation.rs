use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use serde::Deserialize;

use crate::data_file::{
    DataError, inflate_exact, open_layers, parse_metadata, read_optional, region_folders,
};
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
const JITTER_CELLS: f64 = 0.45;
const SLOPE_CELLS: f64 = 2.0;
const CHUNK_CELLS: f64 = 16.0;
const LATTICE_STEPS: usize = 64;
const GROUP_MARGIN_M: f64 = 24.0;
const PALMS_FILE: &str = "palms.json";
const CROWN_AT_ONE_METRE_M: f64 = 0.712;
const CROWN_EXPONENT: f64 = 0.73;
const OPEN_GROWN_WIDENING: f64 = 0.5;
const FOREST_OPENNESS: f64 = 0.35;
const CROWN_SPREAD: f64 = 0.2;
const COVER_OVERLAP: f64 = 1.2;
const PALM_HEIGHT_M: f64 = 6.0;
const PALM_CROWN_PER_HEIGHT: f64 = 0.8;
const PALM_CROWNS_M: (f64, f64) = (2.5, 7.0);
const PALM_CLEARANCE_CELLS: f64 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Species {
    Mango,
    Oiti,
    Ficus,
    Flamboyant,
    Mangrove,
    Palm,
}

impl Species {
    pub const ALL: [Self; 6] = [
        Self::Mango,
        Self::Oiti,
        Self::Ficus,
        Self::Flamboyant,
        Self::Mangrove,
        Self::Palm,
    ];

    fn crown_form(self) -> f64 {
        match self {
            Self::Mango => 1.1,
            Self::Oiti => 0.9,
            Self::Ficus => 1.2,
            Self::Flamboyant => 1.35,
            Self::Mangrove => 0.85,
            Self::Palm => 1.0,
        }
    }
}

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
    palms: Vec<Palm>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Palm {
    pub latitude: f64,
    pub longitude: f64,
    pub height_m: Option<f64>,
    pub crown_m: Option<f64>,
}

#[derive(Deserialize)]
struct PalmFile {
    attribution: String,
    palms: Vec<Palm>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VegetationGrid {
    kinds: Vec<u8>,
    heights: Vec<u8>,
    palms: Vec<Palm>,
}

#[derive(Clone, Copy, Debug)]
pub struct VegetationDetail {
    pub block_cells: usize,
    pub widening: f64,
    pub narrowest_crown_m: f64,
    pub widest_crown_m: f64,
}

#[derive(Clone, Copy)]
struct Crown {
    species: Species,
    diameter_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub column: f64,
    pub row: f64,
    pub source_height_m: Option<f64>,
    pub crown_radius_m: f64,
    pub species: Species,
    pub variation: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TreeInstance {
    pub position: [i16; 3],
    pub turn: i16,
    pub height: u8,
    pub crown_radius: u8,
    pub species: u8,
    pub variation: u8,
    pub ground_slope: [i8; 2],
    pub unused: [i8; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeGroup {
    pub species: Species,
    pub first: u32,
    pub count: u32,
    pub middle: DVec3,
    pub radius_m: f64,
}

pub struct TreeBlock {
    pub groups: Vec<TreeGroup>,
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
        let mut layers = open_layers(
            region_folders(regions, "vegetation")?,
            VegetationMetadata::problem,
        )?;
        let mut palms = Vec::new();
        for (folder, metadata) in &mut layers {
            let path = folder.join(PALMS_FILE);
            let Some(content) = read_optional(&path)? else {
                continue;
            };
            let file: PalmFile = parse_metadata(&path, &content, |_| None)?;
            metadata.attribution = format!("{}; {}", metadata.attribution, file.attribution);
            palms.extend(file.palms);
        }
        Ok(Self { layers, palms })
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
            let bounds = tile.bounds();
            let palms: Vec<Palm> = self
                .palms
                .iter()
                .filter(|palm| {
                    (bounds.west..bounds.east()).contains(&palm.longitude)
                        && (bounds.south()..bounds.north).contains(&palm.latitude)
                })
                .copied()
                .collect();
            let Some(compressed) = read_optional(&path)? else {
                if palms.is_empty() {
                    continue;
                }
                return Ok(Some(VegetationGrid {
                    kinds: vec![0; GRID_BYTES],
                    heights: vec![0; GRID_BYTES],
                    palms,
                }));
            };
            let mut kinds = inflate_exact(&compressed, GRID_BYTES * PLANES.len())
                .map_err(|detail| DataError::InvalidContent { path, detail })?;
            kinds.truncate(GRID_BYTES * 2);
            let heights = kinds.split_off(GRID_BYTES);
            return Ok(Some(VegetationGrid {
                kinds,
                heights,
                palms,
            }));
        }
        Ok(None)
    }
}

impl VegetationGrid {
    pub fn plant(&self, tile: TileId, detail: VegetationDetail) -> Vec<Tree> {
        let bounds = tile.bounds();
        let cell_height_m = bounds.size.to_radians() * SEMI_MAJOR_AXIS_M / GRID_CELLS as f64;
        let cell_area_m2 = cell_height_m * cell_height_m * bounds.latitude(0.5).to_radians().cos();
        let palms = self.palm_trees(tile);
        let mut palm_cells: HashMap<(i32, i32), Vec<(f64, f64)>> = HashMap::new();
        for palm in &palms {
            let cell = (palm.column as i32, palm.row as i32);
            palm_cells
                .entry(cell)
                .or_default()
                .push((palm.column, palm.row));
        }
        let is_beside_palm = |column: f64, row: f64| {
            (-1..=1).any(|south| {
                (-1..=1).any(|east| {
                    palm_cells
                        .get(&(column as i32 + east, row as i32 + south))
                        .is_some_and(|near| {
                            near.iter()
                                .any(|(x, y)| (x - column).hypot(y - row) < PALM_CLEARANCE_CELLS)
                        })
                })
            })
        };
        let block = detail.block_cells;
        let mut trees = Vec::new();
        let mut cells = Vec::new();
        for first in (0..GRID_CELLS).step_by(block).flat_map(|row| {
            (0..GRID_CELLS)
                .step_by(block)
                .map(move |column| (column, row))
        }) {
            cells.clear();
            let mut expected = 0.0;
            for row in first.1..(first.1 + block).min(GRID_CELLS) {
                for column in first.0..(first.0 + block).min(GRID_CELLS) {
                    let cell = row * GRID_CELLS + column;
                    if self.has_tree(cell) {
                        let crown = self.crown(tile, cell, detail);
                        expected += cell_area_m2 * COVER_OVERLAP
                            / (std::f64::consts::PI * (crown.diameter_m / 2.0).powi(2));
                        cells.push((cell, crown));
                    }
                }
            }
            let Some(&(seed, _)) = cells.first() else {
                continue;
            };
            let mut count = (expected + chance(tile, seed, 0)) as usize;
            if block == 1 && self.tree_neighbors(seed, 1) == 1 {
                count = 1;
            }
            for index in 0..count {
                let salt = 8 + 8 * index as u64;
                let place = (index as f64 + chance(tile, seed, salt)) / count as f64;
                let (cell, crown) =
                    cells[((place * cells.len() as f64) as usize).min(cells.len() - 1)];
                let jitter = |salt| (chance(tile, cell, salt) * 2.0 - 1.0) * JITTER_CELLS;
                let column = (cell % GRID_CELLS) as f64 + 0.5 + jitter(salt + 1);
                let row = (cell / GRID_CELLS) as f64 + 0.5 + jitter(salt + 2);
                if is_beside_palm(column, row) {
                    continue;
                }
                let spread: f64 = (3..6)
                    .map(|step| chance(tile, cell, salt + step) - 0.5)
                    .sum();
                let diameter_m = (crown.diameter_m * (spread * 2.0 * CROWN_SPREAD).exp())
                    .clamp(detail.narrowest_crown_m, detail.widest_crown_m);
                let height = self.heights[cell];
                trees.push(Tree {
                    column,
                    row,
                    source_height_m: (height != UNKNOWN_HEIGHT).then_some(f64::from(height)),
                    crown_radius_m: diameter_m / 2.0,
                    species: crown.species,
                    variation: chance(tile, cell, salt + 6),
                });
            }
        }
        trees.extend(palms);
        trees
    }

    fn crown(&self, tile: TileId, cell: usize, detail: VegetationDetail) -> Crown {
        let openness = 1.0 - f64::from(self.tree_neighbors(cell, 2)) / 25.0;
        let pick = chance(tile, cell, 1);
        let species = if self.kinds[cell] == MANGROVE {
            Species::Mangrove
        } else if openness < FOREST_OPENNESS {
            [Species::Mango, Species::Oiti, Species::Ficus][(pick * 2.999) as usize]
        } else if pick < 0.3 {
            Species::Mango
        } else if pick < 0.6 {
            Species::Oiti
        } else if pick < 0.75 {
            Species::Ficus
        } else {
            Species::Flamboyant
        };
        let height_m = match self.heights[cell] {
            UNKNOWN_HEIGHT => UNKNOWN_TREE_HEIGHT_M,
            height => f64::from(height),
        };
        let diameter_m = CROWN_AT_ONE_METRE_M
            * height_m.powf(CROWN_EXPONENT)
            * (1.0 + OPEN_GROWN_WIDENING * openness)
            * species.crown_form()
            * detail.widening;
        Crown {
            species,
            diameter_m: diameter_m.clamp(detail.narrowest_crown_m, detail.widest_crown_m),
        }
    }

    fn tree_neighbors(&self, cell: usize, reach: usize) -> u32 {
        let (column, row) = (cell % GRID_CELLS, cell / GRID_CELLS);
        let around =
            |place: usize| place.saturating_sub(reach)..=(place + reach).min(GRID_CELLS - 1);
        around(row)
            .flat_map(|y| around(column).map(move |x| y * GRID_CELLS + x))
            .filter(|near| self.has_tree(*near))
            .count() as u32
    }

    fn palm_trees(&self, tile: TileId) -> Vec<Tree> {
        let bounds = tile.bounds();
        self.palms
            .iter()
            .map(|palm| {
                let (column, row) = bounds.fractions(palm.latitude, palm.longitude);
                let (column, row) = (column * GRID_CELLS as f64, row * GRID_CELLS as f64);
                let cell = row as usize * GRID_CELLS + column as usize;
                let mapped = self.has_tree(cell) && self.heights[cell] != UNKNOWN_HEIGHT;
                let height_m = palm
                    .height_m
                    .or(mapped.then(|| f64::from(self.heights[cell])));
                let crown_m = palm
                    .crown_m
                    .unwrap_or_else(|| height_m.unwrap_or(PALM_HEIGHT_M) * PALM_CROWN_PER_HEIGHT);
                Tree {
                    column,
                    row,
                    source_height_m: Some(height_m.unwrap_or(PALM_HEIGHT_M)),
                    crown_radius_m: crown_m.clamp(PALM_CROWNS_M.0, PALM_CROWNS_M.1) / 2.0,
                    species: Species::Palm,
                    variation: chance(tile, cell, 2),
                }
            })
            .collect()
    }

    fn has_tree(&self, cell: usize) -> bool {
        matches!(self.kinds[cell], TREE | MANGROVE)
    }
}

impl TreeBlock {
    pub fn build(tile: TileId, trees: &[Tree], ground_m: impl Fn(f64, f64) -> f64) -> Self {
        let bounds = tile.bounds();
        let frame = Geodetic::new(bounds.latitude(0.5), bounds.longitude(0.5), 0.0).enu_frame();
        let lattice: Vec<DVec3> = (0..=LATTICE_STEPS)
            .flat_map(|row| (0..=LATTICE_STEPS).map(move |column| (column, row)))
            .map(|(column, row)| {
                let latitude = bounds.latitude(row as f64 / LATTICE_STEPS as f64);
                let longitude = bounds.longitude(column as f64 / LATTICE_STEPS as f64);
                let on_ellipsoid = Geodetic::new(latitude, longitude, 0.0).to_ecef();
                let position = frame.from_ecef(on_ellipsoid);
                position.with_z(ground_m(latitude, longitude))
            })
            .collect();
        let on_ground = |column: f64, row: f64| {
            let steps = LATTICE_STEPS as f64 / GRID_CELLS as f64;
            let (x, y) = (column * steps, row * steps);
            let west = (x as usize).min(LATTICE_STEPS - 1);
            let north = (y as usize).min(LATTICE_STEPS - 1);
            let at = |east: usize, south: usize| {
                lattice[(north + south) * (LATTICE_STEPS + 1) + west + east]
            };
            let across = x - west as f64;
            at(0, 0)
                .lerp(at(1, 0), across)
                .lerp(at(0, 1).lerp(at(1, 1), across), y - north as f64)
        };
        let key = |tree: &Tree| {
            (
                (tree.row / CHUNK_CELLS) as i32,
                (tree.column / CHUNK_CELLS) as i32,
                tree.species,
            )
        };
        let shuffled = |tree: &Tree| (tree.variation * 977.0).fract();
        let mut trees = trees.to_vec();
        trees.sort_by(|a, b| {
            key(a)
                .cmp(&key(b))
                .then_with(|| shuffled(a).total_cmp(&shuffled(b)))
        });
        let positions: Vec<DVec3> = trees
            .iter()
            .map(|tree| on_ground(tree.column, tree.row))
            .collect();
        let reach = positions
            .iter()
            .fold(DVec3::ONE, |reach, position| reach.max(position.abs()));
        let mut groups = Vec::new();
        let mut first = 0;
        for group in trees.chunk_by(|a, b| key(a) == key(b)) {
            let inside = &positions[first..first + group.len()];
            let low = inside.iter().copied().fold(inside[0], DVec3::min);
            let high = inside.iter().copied().fold(inside[0], DVec3::max);
            let middle = (low + high) / 2.0;
            groups.push(TreeGroup {
                species: group[0].species,
                first: first as u32,
                count: group.len() as u32,
                middle,
                radius_m: middle.distance(high) + GROUP_MARGIN_M,
            });
            first += group.len();
        }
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
                    species: tree.species as u8,
                    variation: fraction(tree.variation),
                    ground_slope: [to_side.z / to_side.x, to_front.z / to_front.y]
                        .map(|slope| (slope.clamp(-1.0, 1.0) * f64::from(i8::MAX)).round() as i8),
                    unused: [0; 2],
                }
            })
            .collect();
        Self {
            groups,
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
        block_cells: 1,
        widening: 1.0,
        narrowest_crown_m: 4.0,
        widest_crown_m: 16.0,
    };
    const FAR: VegetationDetail = VegetationDetail {
        block_cells: 4,
        widening: 2.0,
        narrowest_crown_m: 16.0,
        widest_crown_m: 20.0,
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
            palms: Vec::new(),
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
            palms: Vec::new(),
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
        assert_ne!(trees[0].species, Species::Mangrove);
        assert_eq!(trees[1].species, Species::Mangrove);
    }

    #[test]
    fn a_missing_height_is_not_taken_as_a_real_one() {
        let trees = grid(&[(10, 20, TREE, UNKNOWN_HEIGHT)]).plant(tile(), FULL);
        assert_eq!(trees[0].source_height_m, None);
        let block = TreeBlock::build(tile(), &trees, |_, _| 0.0);
        let height = f64::from(block.trees[0].height) / 255.0 * TALLEST_TREE_M;
        assert!((height - UNKNOWN_TREE_HEIGHT_M).abs() < 0.2);
    }

    fn covered_m2(trees: &[Tree]) -> f64 {
        trees
            .iter()
            .map(|tree| std::f64::consts::PI * tree.crown_radius_m.powi(2))
            .sum()
    }

    #[test]
    fn crowns_follow_the_height_and_cover_the_forest() {
        let trees = forest().plant(tile(), FULL);
        assert_eq!(trees, forest().plant(tile(), FULL));
        assert!(
            trees
                .iter()
                .all(|tree| (2.0..=8.0).contains(&tree.crown_radius_m))
        );
        let area = tile().bounds().size.to_radians() * SEMI_MAJOR_AXIS_M;
        let cover = covered_m2(&trees) / (area * area * 8.1_f64.to_radians().cos());
        assert!((1.0..1.6).contains(&cover), "{cover}");
    }

    #[test]
    fn a_palm_belongs_to_one_tile_only() {
        let folder = Folder::new();
        folder.write("recife/vegetation/metadata.json", METADATA);
        let bounds = tile().bounds();
        let palms = format!(
            r#"{{"attribution":"p","palms":[{{"latitude":{},"longitude":{}}}]}}"#,
            bounds.latitude(0.5),
            bounds.longitude(0.5)
        );
        folder.write("recife/vegetation/palms.json", palms.as_bytes());
        let empty = deflate(&vec![0; GRID_BYTES * 3]);
        let next = tile().neighbor(1, 0).unwrap();
        for tile in [tile(), next] {
            let name = format!("recife/vegetation/{}/{}.bin", tile.x, tile.y);
            folder.write(&name, &empty);
        }
        let store = VegetationStore::open(&folder.0).unwrap();
        let planted = |tile| store.load(tile).unwrap().unwrap().plant(tile, FULL).len();
        assert_eq!((planted(tile()), planted(next)), (1, 0));
    }

    #[test]
    fn distant_forests_have_fewer_and_still_plausible_crowns() {
        let near = forest().plant(tile(), FULL);
        let far = forest().plant(tile(), FAR);
        assert!(far.len() * 8 < near.len());
        assert!(far.iter().all(|tree| tree.crown_radius_m <= 10.0));
        assert!((covered_m2(&far) / covered_m2(&near) - 1.0).abs() < 0.25);
    }

    #[test]
    fn a_surveyed_palm_replaces_the_generated_tree_there() {
        let mut lonely = grid(&[(10, 20, TREE, 9)]);
        let bounds = tile().bounds();
        lonely.palms.push(Palm {
            latitude: bounds.latitude(20.5 / 256.0),
            longitude: bounds.longitude(10.5 / 256.0),
            height_m: None,
            crown_m: None,
        });
        let trees = lonely.plant(tile(), FULL);
        assert!(trees.len() <= 2);
        let palm = trees.last().unwrap();
        assert_eq!(palm.species, Species::Palm);
        assert_eq!(palm.source_height_m, Some(9.0));
        assert!(
            forest()
                .plant(tile(), FULL)
                .iter()
                .all(|tree| tree.species != Species::Palm)
        );
    }

    #[test]
    fn trees_stand_on_the_ground_inside_the_tile() {
        let trees = forest().plant(tile(), FULL);
        let block = TreeBlock::build(tile(), &trees, |_, _| 42.0);
        assert!((block.reach.z - 42.0).abs() < 1e-9);
        assert!(block.reach.truncate().max_element() < 640.0);
        assert!(block.trees.iter().all(|tree| tree.position[2] == i16::MAX));
        let grouped: u32 = block.groups.iter().map(|group| group.count).sum();
        assert_eq!(grouped as usize, block.trees.len());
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
            let mangroves = trees
                .iter()
                .filter(|tree| tree.species == Species::Mangrove)
                .count();
            assert!(trees.len() > 3_000, "{}", trees.len());
            assert_eq!(mangroves * 2 > trees.len(), expects_mangrove);
        }
    }
}
