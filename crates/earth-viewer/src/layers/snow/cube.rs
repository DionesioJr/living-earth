use earth_core::geodesy::Geodetic;
use glam::DVec3;

pub(super) const FACE_SIDE: usize = 512;

pub(super) type Texel = [u8; 2];

pub(super) fn cube_direction(face: usize, column: usize, row: usize) -> DVec3 {
    let centered = |index: usize| (index as f64 + 0.5) / FACE_SIDE as f64 * 2.0 - 1.0;
    let (u, v) = (centered(column), centered(row));
    match face {
        0 => DVec3::new(1.0, -v, -u),
        1 => DVec3::new(-1.0, -v, u),
        2 => DVec3::new(u, 1.0, v),
        3 => DVec3::new(u, -1.0, -v),
        4 => DVec3::new(u, -v, 1.0),
        _ => DVec3::new(-u, -v, -1.0),
    }
}

fn sample((width, height): (usize, usize), values: &[f32], place: Geodetic) -> f32 {
    let x = (place.longitude_deg + 180.0) / 360.0 * width as f64;
    let y = (90.0 - place.latitude_deg) / 180.0 * (height - 1) as f64;
    let (left, top) = (x as usize, (y as usize).min(height - 2));
    let (u, v) = ((x - left as f64) as f32, (y - top as f64) as f32);
    let at = |right: usize, down: usize| values[(top + down) * width + (left + right) % width];
    (at(0, 0) * (1.0 - u) + at(1, 0) * u) * (1.0 - v) + (at(0, 1) * (1.0 - u) + at(1, 1) * u) * v
}

pub(super) fn cube_faces(size: (usize, usize), on_land: &[f32], at_sea: &[f32]) -> Vec<Texel> {
    let to_byte = |value: f32| (value * 255.0).round() as u8;
    let mut faces = Vec::with_capacity(6 * FACE_SIDE * FACE_SIDE * 4 / 3);
    for face in 0..6 {
        let mut side = FACE_SIDE;
        let mut level: Vec<Texel> = (0..side * side)
            .map(|index| {
                let direction = cube_direction(face, index % side, index / side);
                let place = Geodetic::from_direction(direction);
                [on_land, at_sea].map(|values| to_byte(sample(size, values, place)))
            })
            .collect();
        loop {
            faces.extend_from_slice(&level);
            if side == 1 {
                break;
            }
            level = halved(&level, side);
            side /= 2;
        }
    }
    faces
}

fn halved(texels: &[Texel], side: usize) -> Vec<Texel> {
    let half = side / 2;
    (0..half * half)
        .map(|index| {
            let corner = index / half * 2 * side + index % half * 2;
            std::array::from_fn(|channel| {
                let sum: u16 = [corner, corner + 1, corner + side, corner + side + 1]
                    .into_iter()
                    .map(|texel| u16::from(texels[texel][channel]))
                    .sum();
                ((sum + 2) / 4) as u8
            })
        })
        .collect()
}
