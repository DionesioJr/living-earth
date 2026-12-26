use glam::DVec2;

use super::centre::{lettering, outlines};
use super::{CENTRE_SHARE, STAR_SHARE, WHITE_SHARE, arms::ARMS};

const PLATE_SHARE: f64 = 0.027;
const NAMES_LETTERS: usize = 60;

fn bearing(at: DVec2) -> f64 {
    at.x.atan2(at.y).to_degrees().rem_euclid(360.0)
}

#[test]
fn each_arm_stays_in_its_own_sector_of_the_star() {
    for (index, pieces) in ARMS.iter().enumerate() {
        let start = 90.0 * index as f64;
        for (_, points) in pieces.iter() {
            for point in points.iter().map(|at| DVec2::from_array(*at)) {
                assert!((CENTRE_SHARE - 0.006..=STAR_SHARE + 0.002).contains(&point.length()));
                let turn = (bearing(point) - start + 180.0).rem_euclid(360.0) - 180.0;
                assert!((-1.0..=46.0).contains(&turn), "{index}: {turn}");
            }
        }
    }
}

#[test]
fn the_names_sit_on_the_white_ring_and_the_text_fits_the_plate() {
    let lettering = lettering().expect("lettering");
    assert!(lettering.names.len() >= NAMES_LETTERS);
    for point in lettering.names.iter().flat_map(outlines).flatten() {
        assert!(
            (STAR_SHARE..=WHITE_SHARE).contains(&point.length()),
            "{point}"
        );
    }
    assert!(!lettering.plate.is_empty());
    for point in lettering.plate.iter().flat_map(outlines).flatten() {
        assert!(point.length() <= PLATE_SHARE, "{point}");
    }
}
