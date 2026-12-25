mod forcing;
mod reading;

pub use forcing::{TidalForcing, TidalPlace};
pub use reading::{TideAtlas, TideMetadata};

const CONSTITUENT_COUNT: usize = 15;
const INFERRED_COUNT: usize = 4;

const CONSTITUENTS: [&str; CONSTITUENT_COUNT] = [
    "2N2", "J1", "K1", "K2", "M2", "M4", "MF", "MM", "N2", "O1", "P1", "Q1", "S2", "SSA", "T2",
];
const K2: usize = 3;
const M2: usize = 4;
const N2: usize = 8;
const INFERRED_WEIGHTS: [[f64; 3]; INFERRED_COUNT] = [
    [0.069_439_968_323, 0.351_535_557_706, -0.046_278_307_672],
    [-0.006_104_695_053, 0.156_878_802_427, 0.006_755_704_028],
    [0.016_503_557_465, -0.013_307_812_292, 0.007_753_383_202],
    [0.077_137_765_667, -0.051_653_455_134, 0.027_869_916_824],
];

#[cfg(test)]
mod tests;
