use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{Building, BuildingMetadata};
use crate::data_file::{DataError, open_layers, region_folders};
use crate::tile::TileId;
use crate::vector_tiles::{LongitudeLatitude, encoding_problem, read_tile};

const DEGREES_PER_STEP: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LotKind {
    Popular,
    Middle,
    Sparse,
    OldCentre,
    Vacant,
    MappedWall,
    MappedFence,
    MappedHedge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LotEdge {
    Open,
    Wall,
    Front,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lot {
    pub kind: LotKind,
    pub points: Vec<LongitudeLatitude>,
    pub edges: Vec<LotEdge>,
}

#[derive(Debug, Deserialize)]
struct LotTile {
    buildings: usize,
    lots: Vec<(usize, u8, String, Vec<i64>)>,
}

#[derive(Default)]
pub(super) struct LotLayers {
    layers: Vec<(PathBuf, BuildingMetadata)>,
}

impl LotKind {
    fn from_code(code: u8) -> Option<Self> {
        [
            Self::Popular,
            Self::Middle,
            Self::Sparse,
            Self::OldCentre,
            Self::Vacant,
            Self::MappedWall,
            Self::MappedFence,
            Self::MappedHedge,
        ]
        .get(usize::from(code))
        .copied()
    }

    pub fn has_floor(self) -> bool {
        !matches!(
            self,
            Self::MappedWall | Self::MappedFence | Self::MappedHedge
        )
    }
}

impl Lot {
    fn decode(code: u8, tags: &str, steps: &[i64]) -> Option<Self> {
        let kind = LotKind::from_code(code)?;
        let mut at = [0, 0];
        let points: Vec<LongitudeLatitude> = steps
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[east, north]| {
                at = [at[0] + east, at[1] + north];
                at.map(|value| value as f64 * DEGREES_PER_STEP)
            })
            .collect();
        let edges: Vec<LotEdge> = tags
            .chars()
            .map(|tag| match tag {
                'w' => LotEdge::Wall,
                'f' => LotEdge::Front,
                _ => LotEdge::Open,
            })
            .collect();
        let is_closed = edges.len() == points.len();
        let fits = is_closed || (!kind.has_floor() && edges.len() + 1 == points.len());
        (points.len() >= 2 && fits).then_some(Self {
            kind,
            points,
            edges,
        })
    }
}

impl LotLayers {
    pub(super) fn open(regions: &Path) -> Result<Self, DataError> {
        Ok(Self {
            layers: open_layers(
                region_folders(regions, "lots")?,
                |metadata: &BuildingMetadata| encoding_problem(&metadata.encoding),
            )?,
        })
    }

    pub(super) fn attributions(&self) -> impl Iterator<Item = &BuildingMetadata> {
        self.layers.iter().map(|(_, metadata)| metadata)
    }

    pub(super) fn attach(
        &self,
        buildings_folder: &Path,
        tile: TileId,
        buildings: &mut [Building],
    ) -> Result<(), DataError> {
        let region = buildings_folder.parent().and_then(Path::file_name);
        for (folder, _) in &self.layers {
            if folder.parent().and_then(Path::file_name) != region {
                continue;
            }
            let Some(found) = read_tile::<LotTile>(folder, tile)? else {
                continue;
            };
            if found.buildings != buildings.len() {
                continue;
            }
            for (index, code, tags, steps) in found.lots {
                if let (Some(building), Some(lot)) =
                    (buildings.get_mut(index), Lot::decode(code, &tags, &steps))
                {
                    building.lots.push(lot);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_add_up_and_broken_records_are_dropped() {
        let lot = Lot::decode(1, "wfn", &[-34_900_000, -8_000_000, 100, 0, 0, 100]).unwrap();
        assert_eq!(lot.kind, LotKind::Middle);
        assert_eq!(lot.edges, [LotEdge::Wall, LotEdge::Front, LotEdge::Open]);
        assert!((lot.points[2][0] + 34.8999).abs() < 1e-9);
        assert!((lot.points[2][1] + 7.9999).abs() < 1e-9);
        assert!(Lot::decode(9, "w", &[0, 0, 1, 1]).is_none());
        assert!(Lot::decode(0, "w", &[0, 0, 1, 1]).is_none());
        assert!(Lot::decode(5, "w", &[0, 0, 1, 1]).is_some());
    }
}
