use glam::DVec3;

use super::description::ColumnForm;
use super::shapes::{Builder, Paint, Place};

const Y_FORK: f64 = 0.45;
const TREE_FORK: f64 = 0.35;
const TREE_DEPTH_SHARE: f64 = 0.6;

pub(super) struct Column {
    pub form: ColumnForm,
    pub z: [f64; 2],
    pub radius: f64,
    pub spread: f64,
}

pub(super) fn build(
    builder: &mut Builder,
    place: &Place,
    paint: Paint,
    at: [f64; 2],
    column: &Column,
) {
    let &Column {
        form,
        z: [bottom, top],
        radius,
        spread,
    } = column;
    let foot = DVec3::new(at[0], at[1], bottom);
    let head = DVec3::new(at[0], at[1], top);
    let along = DVec3::X * spread;
    let across = DVec3::Y * spread * TREE_DEPTH_SHARE;
    let fork = |share: f64| foot.lerp(head, share);
    let mut limb = |ends: [DVec3; 2], radii: [f64; 2]| builder.beam(place, paint, ends, radii);
    match form {
        ColumnForm::Straight => limb([foot, head], [radius, radius]),
        ColumnForm::V => {
            for side in [-1.0, 1.0] {
                limb([foot, head + along * side], [radius * 0.8, radius]);
            }
        }
        ColumnForm::Y => {
            limb([foot, fork(Y_FORK)], [radius * 1.25, radius]);
            for side in [-1.0, 1.0] {
                limb([fork(Y_FORK), head + along * side], [radius, radius * 0.75]);
            }
        }
        ColumnForm::Tree => {
            limb([foot, fork(TREE_FORK)], [radius * 1.4, radius]);
            for (side, depth) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                limb(
                    [fork(TREE_FORK), head + along * side + across * depth],
                    [radius * 0.8, radius * 0.5],
                );
            }
        }
    }
}
