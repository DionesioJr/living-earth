use super::noise::{Perlin, Worley};

pub fn evenly_spread(layer: &[f64]) -> Vec<u8> {
    let mut order: Vec<usize> = (0..layer.len()).collect();
    order.sort_by(|a, b| layer[*a].total_cmp(&layer[*b]));
    let mut spread = vec![0; layer.len()];
    for (rank, index) in order.into_iter().enumerate() {
        spread[index] = (rank * 256 / layer.len()) as u8;
    }
    spread
}

fn plane(side: usize, sample: impl Fn(f64, f64) -> f64) -> Vec<u8> {
    let values: Vec<f64> = (0..side * side)
        .map(|index| {
            let x = (index % side) as f64 / side as f64;
            let y = (index / side) as f64 / side as f64;
            sample(x, y)
        })
        .collect();
    evenly_spread(&values)
}

fn fbm(cells: [usize; 2], octaves: u32, seed: u64) -> impl Fn(f64, f64) -> f64 {
    let layers: Vec<Perlin> = (0..octaves)
        .map(|octave| {
            let scale = 1 << octave;
            Perlin::new(
                [cells[0] * scale, cells[1] * scale, 1],
                seed + u64::from(octave),
            )
        })
        .collect();
    move |x, y| {
        layers
            .iter()
            .enumerate()
            .map(|(octave, layer)| layer.at([x, y, 0.0]) * 0.55_f64.powi(octave as i32))
            .sum()
    }
}

fn domes(cells: [usize; 2], seed: u64) -> impl Fn(f64, f64) -> f64 {
    let points = Worley::new([cells[0], cells[1], 1], seed);
    move |x, y| {
        let distance = points.nearest([x, y, 0.0])[0];
        (1.0 - distance * distance).max(0.0)
    }
}

fn cumulus(side: usize) -> Vec<u8> {
    let bend = fbm([9, 9], 3, 11);
    let cluster = fbm([4, 4], 2, 21);
    let [large, medium, small] =
        [(17, 1), (37, 2), (79, 3)].map(|(cells, seed)| domes([cells; 2], seed));
    plane(side, move |x, y| {
        let shift = bend(x, y) * 0.035;
        let (u, v) = (x + shift, y - shift);
        large(u, v) + medium(u, v) * 0.55 + small(u, v) * 0.28 + cluster(x, y) * 0.6
    })
}

fn stratocumulus(side: usize) -> Vec<u8> {
    let cells = Worley::new([26, 44, 1], 31);
    let fine = Worley::new([70, 90, 1], 32);
    let bend = fbm([7, 7], 3, 33);
    let patches = fbm([5, 5], 3, 34);
    plane(side, move |x, y| {
        let shift = bend(x, y) * 0.04;
        let [near, next] = cells.nearest([x + shift, y + shift, 0.0]);
        (next - near).min(0.7) + (1.0 - fine.nearest([x, y, 0.0])[0]) * 0.3 + patches(x, y) * 0.55
    })
}

fn altocumulus(side: usize) -> Vec<u8> {
    let puffs = domes([36, 46], 41);
    let grain = fbm([80, 80], 2, 42);
    let bands = fbm([4, 9], 3, 43);
    let bend = fbm([11, 11], 2, 44);
    plane(side, move |x, y| {
        let shift = bend(x, y) * 0.02;
        puffs(x + shift, y - shift) + grain(x, y) * 0.3 + bands(x, y) * 1.1
    })
}

fn cirrus(side: usize) -> Vec<u8> {
    let long = fbm([3, 36], 4, 51);
    let fine = fbm([9, 120], 2, 52);
    let bend = fbm([3, 5], 3, 53);
    let patches = fbm([3, 6], 3, 54);
    plane(side, move |x, y| {
        let lifted = y + bend(x, y) * 0.09;
        long(x, lifted) + fine(x, lifted) * 0.45 + patches(x, lifted) * 0.9
    })
}

fn sheet(side: usize) -> Vec<u8> {
    let soft = fbm([7, 7], 5, 61);
    plane(side, soft)
}

fn ripples(side: usize) -> Vec<u8> {
    let grains = domes([64, 64], 71);
    let bend = fbm([6, 6], 3, 72);
    let patches = fbm([5, 5], 3, 73);
    plane(side, move |x, y| {
        let wave = (std::f64::consts::TAU * (26.0 * x + 9.0 * y + bend(x, y) * 3.0)).sin();
        grains(x, y) * 0.8 + wave * 0.3 + patches(x, y) * 1.4
    })
}

fn mesoscale(side: usize) -> Vec<u8> {
    let broad = fbm([6, 6], 6, 81);
    let cells = domes([19, 19], 82);
    let bend = fbm([10, 10], 3, 83);
    plane(side, move |x, y| {
        let shift = bend(x, y) * 0.05;
        broad(x + shift, y + shift) + cells(x + shift, y - shift) * 0.22
    })
}

fn interleave(channels: [Vec<u8>; 4]) -> Vec<[u8; 4]> {
    let [first, second, third, fourth] = channels;
    (0..first.len())
        .map(|i| [first[i], second[i], third[i], fourth[i]])
        .collect()
}

pub fn placement(side: usize) -> Vec<[u8; 4]> {
    std::thread::scope(|scope| {
        let jobs = [cumulus, stratocumulus, altocumulus, cirrus]
            .map(|make| scope.spawn(move || make(side)));
        interleave(jobs.map(|job| job.join().unwrap_or_else(|_| vec![0; side * side])))
    })
}

pub fn sheets(side: usize) -> Vec<[u8; 4]> {
    std::thread::scope(|scope| {
        let jobs = [sheet, ripples, mesoscale, sheet].map(|make| scope.spawn(move || make(side)));
        interleave(jobs.map(|job| job.join().unwrap_or_else(|_| vec![0; side * side])))
    })
}
