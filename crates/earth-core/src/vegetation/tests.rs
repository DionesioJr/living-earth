use super::planting::{JITTER_CELLS, MANGROVE, TREE};
use super::*;
use crate::data_file::DataError;
use crate::data_file::tests::{Folder, deflate, real_data};
use crate::geodesy::SEMI_MAJOR_AXIS_M;
use crate::tile::TileId;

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
        paving: None,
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
        paving: None,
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

#[test]
fn trees_moved_off_a_street_stay_out_of_the_buildings_beside_it() {
    use crate::city_details::{DetailTile, Floor, FloorKind};

    let bounds = tile().bounds();
    let ring = |from: (f64, f64), to: (f64, f64)| {
        vec![
            [
                (from.0, from.1),
                (to.0, from.1),
                (to.0, to.1),
                (from.0, to.1),
            ]
            .map(|(column, row)| {
                let cells = GRID_CELLS as f64;
                [
                    bounds.longitude(column / cells),
                    bounds.latitude(row / cells),
                ]
            })
            .to_vec(),
        ]
    };
    let details = DetailTile {
        floors: vec![Floor {
            kind: FloorKind::Plaza,
            order: 0,
            rings: ring((40.0, 100.0), (200.0, 102.0)),
        }],
        ..DetailTile::default()
    };
    let house = ring((40.0, 102.0), (200.0, 110.0));
    let paving = Paving::build(
        tile(),
        &PavingSources {
            details: &details,
            streets: &[],
            buildings: std::slice::from_ref(&house),
            centre: &[],
        },
    );
    let mut planted = grid(
        &(60..180)
            .step_by(4)
            .map(|column| (column, 101, TREE, 9))
            .collect::<Vec<_>>(),
    );
    planted.paving = paving;
    let trees = planted.plant(tile(), FULL);
    assert!(!trees.is_empty());
    for tree in trees {
        assert!(tree.row < 102.0, "{} {}", tree.column, tree.row);
    }
}
