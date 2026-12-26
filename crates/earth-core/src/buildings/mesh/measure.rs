use glam::DVec2;

pub(super) fn spread(rings: Vec<Vec<DVec2>>, distance_m: f64) -> Vec<Vec<DVec2>> {
    let outline = &rings[0];
    let centre = outline.iter().sum::<DVec2>() / outline.len() as f64;
    rings
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|point| *point + (*point - centre).normalize_or_zero() * distance_m)
                .collect()
        })
        .collect()
}

pub(super) fn decimetres(metres: f64) -> u16 {
    (metres * 10.0).round().clamp(0.0, f64::from(u16::MAX)) as u16
}

pub(super) fn area(ring: &[DVec2]) -> f64 {
    let twice: f64 = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| a.perp_dot(*b))
        .sum();
    twice.abs() / 2.0
}

pub(super) fn percentile(values: &mut [f64], share: f64) -> f64 {
    let index = ((values.len().saturating_sub(1)) as f64 * share).round() as usize;
    *values.select_nth_unstable_by(index, f64::total_cmp).1
}
