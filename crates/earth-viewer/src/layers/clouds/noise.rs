pub fn hash(seed: u64) -> f64 {
    let mut state = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    state = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    state = (state ^ (state >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((state ^ (state >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
}

pub struct Worley {
    cells: [usize; 3],
    points: Vec<[f64; 3]>,
}

impl Worley {
    pub fn new(cells: [usize; 3], seed: u64) -> Self {
        let total = cells[0] * cells[1] * cells[2];
        let points = (0..total as u64)
            .map(|index| [0, 1, 2].map(|axis| hash(seed.wrapping_mul(1 << 40) + index * 3 + axis)))
            .collect();
        Self { cells, points }
    }

    pub fn nearest(&self, at: [f64; 3]) -> [f64; 2] {
        let scaled: [f64; 3] = std::array::from_fn(|axis| at[axis] * self.cells[axis] as f64);
        let mut found = [f64::MAX; 2];
        let depth = if self.cells[2] > 1 { -1..2 } else { 0..1 };
        for z in depth {
            for y in -1..2 {
                for x in -1..2 {
                    let step = [x, y, z];
                    let cell: [i64; 3] =
                        std::array::from_fn(|axis| scaled[axis] as i64 + i64::from(step[axis]));
                    let [column, row, layer] = std::array::from_fn(|axis| {
                        cell[axis].rem_euclid(self.cells[axis] as i64) as usize
                    });
                    let point = self.points[(layer * self.cells[1] + row) * self.cells[0] + column];
                    let mut squared = 0.0;
                    for axis in 0..3 {
                        let flat = axis == 2 && self.cells[2] == 1;
                        let offset = if flat {
                            0.0
                        } else {
                            cell[axis] as f64 + point[axis] - scaled[axis]
                        };
                        squared += offset * offset;
                    }
                    if squared < found[0] {
                        found = [squared, found[0]];
                    } else if squared < found[1] {
                        found[1] = squared;
                    }
                }
            }
        }
        found.map(f64::sqrt)
    }

    pub fn billows(&self, at: [f64; 3]) -> f64 {
        1.0 - self.nearest(at)[0].min(1.0)
    }
}

pub struct Perlin {
    cells: [usize; 3],
    seed: u64,
}

impl Perlin {
    pub fn new(cells: [usize; 3], seed: u64) -> Self {
        Self { cells, seed }
    }

    pub fn at(&self, at: [f64; 3]) -> f64 {
        let scaled: [f64; 3] = std::array::from_fn(|axis| at[axis] * self.cells[axis] as f64);
        let base = scaled.map(f64::floor);
        let part: [f64; 3] = std::array::from_fn(|axis| scaled[axis] - base[axis]);
        let fade = part.map(|t| t * t * t * (t * (t * 6.0 - 15.0) + 10.0));
        let mut total = 0.0;
        for corner in 0..8_usize {
            let step: [usize; 3] = std::array::from_fn(|axis| (corner >> axis) & 1);
            let [column, row, layer] = std::array::from_fn(|axis| {
                (base[axis] as i64 + step[axis] as i64).rem_euclid(self.cells[axis] as i64) as u64
            });
            let random = hash(self.seed << 48 | layer << 32 | row << 16 | column);
            let turn = std::f64::consts::TAU * random;
            let tilt = 2.0 * hash((random * 1.0e15) as u64) - 1.0;
            let level = (1.0 - tilt * tilt).sqrt();
            let gradient = [level * turn.cos(), level * turn.sin(), tilt];
            let dot: f64 = (0..3)
                .map(|axis| gradient[axis] * (part[axis] - step[axis] as f64))
                .sum();
            let weight: f64 = (0..3)
                .map(|axis| {
                    if step[axis] == 1 {
                        fade[axis]
                    } else {
                        1.0 - fade[axis]
                    }
                })
                .product();
            total += dot * weight;
        }
        total
    }
}

pub fn centred(values: &mut [f64], spread: f64) {
    let count = values.len() as f64;
    let mean = values.iter().sum::<f64>() / count;
    let deviation = (values.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / count).sqrt();
    for value in values {
        *value = (0.5 + (*value - mean) / deviation.max(1e-9) * spread).clamp(0.0, 1.0);
    }
}

fn voxels(side: usize, sample: impl Fn([f64; 3]) -> f64 + Sync) -> Vec<f64> {
    let mut values = vec![0.0; side * side * side];
    std::thread::scope(|scope| {
        for (part, slice) in values
            .chunks_mut(side * side * side.div_ceil(4))
            .enumerate()
        {
            let sample = &sample;
            scope.spawn(move || {
                let first = part * side * side * side.div_ceil(4);
                for (offset, value) in slice.iter_mut().enumerate() {
                    let index = first + offset;
                    let at = [index % side, index / side % side, index / (side * side)];
                    *value = sample(at.map(|step| (step as f64 + 0.5) / side as f64));
                }
            });
        }
    });
    values
}

fn worley_sum(frequencies: [usize; 3], seed: u64) -> impl Fn([f64; 3]) -> f64 {
    let layers = frequencies.map(|cells| Worley::new([cells; 3], seed + cells as u64));
    move |at| {
        layers[0].billows(at) * 0.625 + layers[1].billows(at) * 0.25 + layers[2].billows(at) * 0.125
    }
}

pub fn billow_volume(side: usize) -> Vec<[u8; 4]> {
    let perlin = [4, 8, 16].map(|cells| Perlin::new([cells; 3], cells as u64));
    let low = worley_sum([6, 12, 24], 100);
    let middle = worley_sum([8, 16, 32], 200);
    let high = worley_sum([12, 24, 48], 300);
    let mut shape = voxels(side, |at| {
        let smooth = perlin[0].at(at) + perlin[1].at(at) * 0.5 + perlin[2].at(at) * 0.25;
        let smooth = (0.5 + smooth * 0.7).clamp(0.0, 1.0);
        let floor = low(at);
        floor + smooth * (1.0 - floor)
    });
    let mut others = [voxels(side, middle), voxels(side, high)];
    centred(&mut shape, 0.2);
    for channel in &mut others {
        centred(channel, 0.2);
    }
    (0..shape.len())
        .map(|i| [shape[i], others[0][i], others[1][i], 1.0].map(to_byte))
        .collect()
}

pub fn erosion_volume(side: usize) -> Vec<[u8; 4]> {
    let [grain, wisps] = [([4, 8, 16], 400), ([6, 12, 24], 500)].map(|(cells, seed)| {
        let billows = worley_sum(cells, seed);
        let mut values = voxels(side, |at| 1.0 - billows(at));
        centred(&mut values, 0.22);
        values
    });
    grain
        .into_iter()
        .zip(wisps)
        .map(|(grain, wisp)| [grain, wisp, grain, 1.0].map(to_byte))
        .collect()
}

pub fn to_byte(fraction: f64) -> u8 {
    (fraction.clamp(0.0, 1.0) * 255.0).round() as u8
}
