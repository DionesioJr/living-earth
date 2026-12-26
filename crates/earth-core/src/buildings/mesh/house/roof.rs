use glam::DVec2;

use super::super::super::cut::{below, span};
use super::super::super::houses::{Covering, draw};

#[derive(Clone, Copy)]
pub(super) struct Slope {
    pub axis: DVec2,
    pub from: f64,
    pub base: f64,
    pub per_metre: f64,
}

impl Slope {
    pub(super) fn at(&self, point: DVec2) -> f64 {
        self.base + (point.dot(self.axis) - self.from) * self.per_metre
    }
}

pub(super) struct Piece {
    pub ring: Vec<DVec2>,
    pub slope: Slope,
    pub cut: Option<(DVec2, f64)>,
}

pub(super) fn pieces(
    body: &[DVec2],
    covering: Covering,
    front: DVec2,
    seed: u32,
    height: [f64; 2],
) -> Vec<Piece> {
    let [ground_eave, total] = height;
    let [across, along] = [front, front.perp()].map(|axis| span(body, axis));
    let flat = |base| {
        vec![Piece {
            ring: body.to_vec(),
            slope: Slope {
                axis: front,
                from: 0.0,
                base,
                per_metre: 0.0,
            },
            cut: None,
        }]
    };
    let rise = |width: f64| match covering {
        Covering::ClayGable => (width * 0.17).min(1.5),
        Covering::ClaySingle => (width * 0.12).min(1.1),
        Covering::FibreSingle => (width * 0.09).min(0.8),
        Covering::Slab => 0.0,
    };
    match covering {
        Covering::Slab => flat(total),
        Covering::ClaySingle | Covering::FibreSingle => {
            let width = (across[1] - across[0]).max(0.5);
            let rise = rise(width);
            vec![Piece {
                ring: body.to_vec(),
                slope: Slope {
                    axis: front,
                    from: across[0],
                    base: (total - rise).max(ground_eave),
                    per_metre: rise / width,
                },
                cut: None,
            }]
        }
        Covering::ClayGable => {
            let ridge_follows_street = (along[1] - along[0]) * 1.15 >= across[1] - across[0]
                || draw(seed, 11).is_multiple_of(3);
            let (axis, [low, high]) = if ridge_follows_street {
                (front, across)
            } else {
                (front.perp(), along)
            };
            let half = ((high - low) / 2.0).max(0.25);
            let middle = low + half;
            let rise = rise(high - low);
            let eave = (total - rise * 0.6).max(ground_eave);
            let found: Vec<Piece> = [(axis, low, middle), (-axis, -high, -middle)]
                .into_iter()
                .map(|(axis, from, limit)| Piece {
                    ring: below(body, axis, limit),
                    slope: Slope {
                        axis,
                        from,
                        base: eave,
                        per_metre: rise / half,
                    },
                    cut: Some((axis, limit)),
                })
                .filter(|piece| !piece.ring.is_empty())
                .collect();
            if found.is_empty() { flat(total) } else { found }
        }
    }
}
