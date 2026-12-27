use glam::DVec2;

use super::super::builder::{Builder, Color, ROCK};
use super::{PropKind, at};

const PACKED: &[u8] = include_bytes!("../../../../../assets/rocks/rocks.bin");
const DARK: Color = [0.052, 0.047, 0.042];
const WARM: Color = [0.075, 0.062, 0.049];
const SUNK_SHARE: f64 = 0.12;

struct Shape {
    corners: &'static [u8],
    faces: &'static [u8],
}

fn shape(wanted: usize) -> Option<Shape> {
    let mut rest = PACKED;
    for index in 0.. {
        let (head, tail) = rest.split_first_chunk::<8>()?;
        let count = |from: usize| {
            u32::from_le_bytes([head[from], head[from + 1], head[from + 2], head[from + 3]])
                as usize
        };
        let (corners, tail) = tail.split_at_checked(count(0) * 12)?;
        let (faces, tail) = tail.split_at_checked(count(4) * 6)?;
        if index == wanted {
            return Some(Shape { corners, faces });
        }
        rest = tail;
    }
    None
}

fn rock(builder: &mut Builder, index: usize, width_m: f64, tall: f64, color: Color) {
    let Some(found) = shape(index) else {
        return;
    };
    let (values, _) = found.corners.as_chunks::<4>();
    let corner = |vertex: usize| {
        let read = |axis: usize| f64::from(f32::from_le_bytes(values[vertex * 3 + axis]));
        let spot = DVec2::new(read(0), read(1)) * width_m;
        at(spot.x, spot.y, (read(2) * tall - SUNK_SHARE) * width_m)
    };
    for face in found.faces.as_chunks::<6>().0 {
        let pick = |side: usize| {
            corner(usize::from(u16::from_le_bytes([
                face[side * 2],
                face[side * 2 + 1],
            ])))
        };
        builder.triangle([pick(0), pick(1), pick(2)], color, ROCK);
    }
}

fn look(kind: PropKind) -> Option<(usize, f64, f64, Color)> {
    match kind {
        PropKind::RockLarge => Some((0, 2.9, 1.1, DARK)),
        PropKind::RockRound => Some((1, 2.4, 1.0, WARM)),
        PropKind::RockFlat => Some((2, 2.6, 1.0, DARK)),
        PropKind::RockSmall => Some((3, 1.1, 1.0, WARM)),
        PropKind::RockShard => Some((4, 0.9, 1.0, DARK)),
        _ => None,
    }
}

pub(super) fn draw(builder: &mut Builder, kind: PropKind) {
    if let Some((index, width, tall, color)) = look(kind) {
        rock(builder, index * 2, width, tall, color);
    }
}

pub(super) fn draw_far(builder: &mut Builder, kind: PropKind) -> bool {
    let Some((index, width, tall, color)) = look(kind) else {
        return false;
    };
    rock(builder, index * 2 + 1, width, tall, color);
    true
}
