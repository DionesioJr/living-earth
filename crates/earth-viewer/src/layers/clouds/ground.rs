use std::path::{Path, PathBuf};

use earth_core::terrain::TerrainStore;
use earth_core::tile::TileId;

const COLUMNS: usize = 360;
const ROWS: usize = 181;

pub fn smooth_ground(terrain: &Path) -> Result<Vec<f64>, String> {
    let store = TerrainStore::open(terrain, &PathBuf::new()).map_err(|error| error.to_string())?;
    let halves = TileId::ROOTS.map(|id| (id.bounds(), store.load(id).heightfield));
    let measured: Vec<f64> = (0..COLUMNS * ROWS)
        .map(|index| {
            let longitude = (index % COLUMNS) as f64 - 180.0;
            let latitude = 90.0 - (index / COLUMNS) as f64;
            let (bounds, heights) = &halves[usize::from(longitude >= 0.0)];
            let (column, row) = bounds.fractions(latitude, longitude);
            heights.sample(column, row).max(0.0)
        })
        .collect();
    let average = |values: &mut dyn Iterator<Item = f64>| values.sum::<f64>() / 9.0;
    Ok(around(&around(&measured, average), average))
}

fn around(grid: &[f64], combine: impl Fn(&mut dyn Iterator<Item = f64>) -> f64) -> Vec<f64> {
    (0..grid.len())
        .map(|index| {
            let (column, row) = (index % COLUMNS, index / COLUMNS);
            let mut values = (0..9).map(|step| {
                let column = (column + COLUMNS + step % 3 - 1) % COLUMNS;
                let row = (row + step / 3).saturating_sub(1).min(ROWS - 1);
                grid[row * COLUMNS + column]
            });
            combine(&mut values)
        })
        .collect()
}

pub fn sample_ground(ground: &[f64], latitude: f64, longitude: f64) -> f64 {
    if ground.len() < COLUMNS * ROWS {
        return 0.0;
    }
    let column = ((longitude + 180.0).round() as usize) % COLUMNS;
    let row = ((90.0 - latitude).round() as usize).min(ROWS - 1);
    ground[row * COLUMNS + column]
}
