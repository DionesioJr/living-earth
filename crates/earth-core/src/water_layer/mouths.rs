use std::collections::VecDeque;

use crate::data_file::DataError;
use crate::tile::{TILE_CELLS, TILE_SAMPLES, TileId};
use crate::water::{WaterClass, WaterMask, WaterStore};

const FINEST_LEVEL: u8 = 12;
const FIRST_LEVEL_WITH_NEIGHBOURS: u8 = 8;
const TIDE_CELLS: usize = 16;
const FEWEST_TIDE_CELLS: usize = 6;
const PLUME_CELLS: usize = 40;
const FEWEST_PLUME_CELLS: usize = 12;
const MARGIN: usize = PLUME_CELLS;
const SIDE: usize = TILE_SAMPLES + 2 * MARGIN;

pub(super) struct Mouths {
    salt: Vec<f32>,
    plume: Vec<f32>,
}

impl Mouths {
    pub(super) fn find(
        masks: &WaterStore,
        tile: TileId,
        mask: &WaterMask,
    ) -> Result<Option<Self>, DataError> {
        if !mask
            .classes()
            .iter()
            .any(|class| is_sea(*class) || is_inland(*class))
        {
            return Ok(None);
        }
        let mut around: [Option<WaterMask>; 9] = Default::default();
        if tile.level >= FIRST_LEVEL_WITH_NEIGHBOURS {
            for (index, slot) in around.iter_mut().enumerate() {
                let (east, south) = (index as i32 % 3 - 1, index as i32 / 3 - 1);
                if (east, south) != (0, 0)
                    && let Some(neighbor) = tile.neighbor(east, south)
                {
                    *slot = masks.load(neighbor)?.map(|loaded| loaded.mask);
                }
            }
        }
        let classes: Vec<WaterClass> = (0..SIDE * SIDE)
            .map(|index| {
                let (east, column) = split(index % SIDE);
                let (south, row) = split(index / SIDE);
                let place = south * 3 + east;
                let from = if place == 4 {
                    Some(mask)
                } else {
                    around[place].as_ref()
                };
                from.map_or(WaterClass::Unknown, |mask| mask.at(column, row))
            })
            .collect();
        if !classes.iter().any(|class| is_sea(*class))
            || !classes.iter().any(|class| is_inland(*class))
        {
            return Ok(None);
        }
        let coarser = FINEST_LEVEL.saturating_sub(tile.level).min(8);
        let tide = (TIDE_CELLS >> coarser).max(FEWEST_TIDE_CELLS);
        let plume = (PLUME_CELLS >> coarser).max(FEWEST_PLUME_CELLS);
        Ok(Some(Self {
            salt: spread(&classes, is_sea, is_inland, tide),
            plume: spread(&classes, is_inland, is_sea, plume),
        }))
    }

    pub(super) fn salt_at(&self, column: usize, row: usize) -> f32 {
        self.salt[inside(column, row)]
    }

    pub(super) fn plume_at(&self, column: usize, row: usize) -> f32 {
        self.plume[inside(column, row)]
    }
}

fn spread(
    classes: &[WaterClass],
    from: fn(WaterClass) -> bool,
    through: fn(WaterClass) -> bool,
    reach: usize,
) -> Vec<f32> {
    let mut share = vec![0.0; classes.len()];
    let mut queue = VecDeque::new();
    for (index, class) in classes.iter().enumerate() {
        if from(*class) {
            share[index] = 1.0;
            queue.push_back((index, 0));
        }
    }
    while let Some((index, distance)) = queue.pop_front() {
        if distance == reach {
            continue;
        }
        let (column, row) = (index % SIDE, index / SIDE);
        let neighbours = [
            (column > 0).then(|| index - 1),
            (column + 1 < SIDE).then(|| index + 1),
            (row > 0).then(|| index - SIDE),
            (row + 1 < SIDE).then(|| index + SIDE),
        ];
        for next in neighbours.into_iter().flatten() {
            if share[next] == 0.0 && through(classes[next]) {
                share[next] = 1.0 - (distance + 1) as f32 / (reach + 1) as f32;
                queue.push_back((next, distance + 1));
            }
        }
    }
    share
}

fn inside(column: usize, row: usize) -> usize {
    (row + MARGIN) * SIDE + column + MARGIN
}

fn is_sea(class: WaterClass) -> bool {
    class == WaterClass::Ocean
}

fn is_inland(class: WaterClass) -> bool {
    matches!(class, WaterClass::River | WaterClass::Lake)
}

fn split(position: usize) -> (usize, usize) {
    if position < MARGIN {
        (0, TILE_CELLS + position - MARGIN)
    } else if position < MARGIN + TILE_SAMPLES {
        (1, position - MARGIN)
    } else {
        (2, position - MARGIN - TILE_CELLS)
    }
}
