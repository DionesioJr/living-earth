use glam::DVec2;

const OUTLINE_TOLERANCE_M: f64 = 0.3;

pub(super) fn enclosing_rectangle(outline: &[DVec2]) -> Vec<DVec2> {
    let around = |along: DVec2| {
        let across = along.perp();
        let start = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        let (low, high) = outline.iter().fold(start, |(low, high), point| {
            let turned = DVec2::new(point.dot(along), point.dot(across));
            (low.min(turned), high.max(turned))
        });
        let corner = |x: f64, y: f64| along * x + across * y;
        let sides = high - low;
        (
            sides.x * sides.y,
            vec![
                corner(low.x, low.y),
                corner(high.x, low.y),
                corner(high.x, high.y),
                corner(low.x, high.y),
            ],
        )
    };
    (0..outline.len())
        .filter_map(|index| (outline[(index + 1) % outline.len()] - outline[index]).try_normalize())
        .map(around)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or_else(|| outline.to_vec(), |(_, corners)| corners)
}

pub(super) fn simplified(ring: &[DVec2]) -> Vec<DVec2> {
    let farthest = (0..ring.len())
        .max_by(|a, b| {
            let distance = |index: usize| ring[index].distance_squared(ring[0]);
            distance(*a).total_cmp(&distance(*b))
        })
        .unwrap_or(0);
    let mut kept = vec![ring[0]];
    keep_corners(&ring[..=farthest], &mut kept);
    let back: Vec<DVec2> = ring[farthest..].iter().chain(&ring[..1]).copied().collect();
    keep_corners(&back, &mut kept);
    kept.pop();
    if kept.len() < 3 { ring.to_vec() } else { kept }
}

fn keep_corners(line: &[DVec2], kept: &mut Vec<DVec2>) {
    let last = line.len() - 1;
    let (start, end) = (line[0], line[last]);
    let deviation = |point: DVec2| {
        let along = end - start;
        let position = (point - start).dot(along) / along.length_squared().max(1e-12);
        point.distance(start + along * position.clamp(0.0, 1.0))
    };
    let widest = (1..last)
        .map(|index| (index, deviation(line[index])))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, distance)| *distance > OUTLINE_TOLERANCE_M);
    match widest {
        Some((index, _)) => {
            keep_corners(&line[..=index], kept);
            keep_corners(&line[index..], kept);
        }
        None => kept.push(end),
    }
}
