use super::visibility::{Observer, TileShape};
use super::*;
use crate::geodesy::Geodetic;
use crate::terrain::Heightfield;
use crate::terrain::LOWEST_ELEVATION_M;

const HALF_ANGLE_DEG: f64 = 25.0;

fn looking(latitude: f64, longitude: f64, height: f64, tilt_deg: f64) -> LodView {
    let frame = Geodetic::new(latitude, longitude, height).enu_frame();
    let (sin_tilt, cos_tilt) = tilt_deg.to_radians().sin_cos();
    let forward = -frame.up * cos_tilt + frame.north * sin_tilt;
    let up = frame.up * sin_tilt + frame.north * cos_tilt;
    let half_angle = HALF_ANGLE_DEG.to_radians();
    let side = |axis: DVec3| forward * half_angle.sin() + axis * half_angle.cos();
    LodView {
        eye: frame.origin,
        ahead: frame.origin,
        frustum_normals: [
            side(frame.east),
            side(-frame.east),
            side(up),
            side(-up),
            forward,
        ],
        pixels_per_radian: 1000.0,
        exaggeration: 1.0,
        ground_height_m: 0.0,
        occluder_height_m: LOWEST_ELEVATION_M,
        capacity: 0,
    }
}

fn looking_down(latitude: f64, longitude: f64, height: f64) -> LodView {
    looking(latitude, longitude, height, 0.0)
}

fn flat(tile: TileId) -> Option<TileDetail> {
    Some(TileDetail {
        elevations: Elevations {
            lowest_m: 0.0,
            highest_m: 0.0,
        },
        steps: Vec::new(),
        shape: TileShape::new(tile),
        children: tile.children().map(TileShape::new),
    })
}

fn contains(tile: &TileId, latitude: f64, longitude: f64) -> bool {
    TileId::containing(tile.level, latitude, longitude) == *tile
}

#[test]
fn requests_roots_before_anything_else() {
    let nothing = |_| None::<TileDetail>;
    let selection = select(&looking_down(0.0, 0.0, 1.0e6), nothing, |_| true);
    assert!(selection.draw.is_empty());
    assert_eq!(selection.missing.len(), 2);
}

#[test]
fn detail_grows_as_the_camera_descends() {
    let mut previous = 0;
    for height in [5.0e8, 2.0e7, 3.0e6, 5.0e5, 2.0e4] {
        for (lat, lon) in [(-8.05, -34.9), (89.9, 10.0), (0.0, 179.99)] {
            let selection = select(&looking_down(lat, lon, height), flat, |t| t.level < 7);
            assert!(selection.missing.is_empty());
            assert_eq!(
                selection
                    .draw
                    .iter()
                    .filter(|t| contains(&t.id, lat, lon))
                    .count(),
                1
            );
            let limit = if lat > 85.0 { 260 } else { 60 };
            assert!(
                selection.draw.len() < limit,
                "{lat} {height}: {}",
                selection.draw.len()
            );
        }
        let selection = select(&looking_down(-8.05, -34.9, height), flat, |t| t.level < 7);
        let level = selection.draw.iter().map(|t| t.id.level).max().unwrap();
        assert!(level >= previous);
        previous = level;
    }
    assert_eq!(previous, 7);
}

#[test]
fn keeps_parent_until_children_arrive() {
    let selection = select(
        &looking_down(10.0, 20.0, 1.0e5),
        |tile| flat(tile).filter(|_| tile.level == 0),
        |_| true,
    );
    assert!(selection.draw.iter().all(|tile| tile.id.level == 0));
    assert!(selection.missing.iter().all(|tile| tile.level == 1));
    assert!(!selection.missing.is_empty());
}

fn is_within(tile: TileId, ancestor: TileId) -> bool {
    std::iter::successors(Some(tile), |tile| tile.parent()).any(|tile| tile == ancestor)
}

fn assert_detail_holds(path: &[(f64, f64, f64)]) {
    const LOADS_PER_FRAME: usize = 3;
    let can_refine = |tile: TileId| tile.level < 12;
    let mut loaded: HashSet<TileId> = HashSet::new();
    let first = path[0];
    let start = looking(first.0, -34.9, first.1, first.2);
    let mut drawn: Vec<TileId> = loop {
        let selection = select(
            &start,
            |tile| flat(tile).filter(|_| loaded.contains(&tile)),
            can_refine,
        );
        if selection.missing.is_empty() {
            break selection.draw.iter().map(|tile| tile.id).collect();
        }
        loaded.extend(selection.missing);
    };
    for (frame, &(latitude, height, tilt)) in path.iter().enumerate() {
        let view = looking(latitude, -34.9, height, tilt);
        let selection = select(
            &view,
            |tile| flat(tile).filter(|_| loaded.contains(&tile)),
            can_refine,
        );
        let ideal = select(&view, flat, can_refine);
        for wanted in &ideal.draw {
            let was_drawn = drawn.iter().any(|tile| is_within(*tile, wanted.id));
            let is_coarser = selection
                .draw
                .iter()
                .any(|tile| tile.id != wanted.id && is_within(wanted.id, tile.id));
            assert!(
                !(was_drawn && is_coarser),
                "frame {frame}: {:?} fell back",
                wanted.id
            );
        }
        for tile in &selection.draw {
            assert!(
                !selection
                    .draw
                    .iter()
                    .any(|other| other.id != tile.id && is_within(other.id, tile.id))
            );
        }
        drawn = selection.draw.iter().map(|tile| tile.id).collect();
        loaded.extend(selection.missing.iter().take(LOADS_PER_FRAME));
    }
}

fn there_and_back(steps: usize, pose: impl Fn(f64) -> (f64, f64, f64)) -> Vec<(f64, f64, f64)> {
    let out = (0..=steps).map(|step| step as f64 / steps as f64);
    out.clone().chain(out.rev()).map(pose).collect()
}

#[test]
fn detail_holds_while_tilting_up_and_down() {
    assert_detail_holds(&there_and_back(60, |t| (-8.05, 2_000.0, 20.0 + 65.0 * t)));
}

#[test]
fn detail_holds_while_moving_forward_and_back() {
    assert_detail_holds(&there_and_back(60, |t| (-8.05 + 0.3 * t, 2_000.0, 50.0)));
}

#[test]
fn detail_holds_while_going_up_and_down() {
    assert_detail_holds(&there_and_back(60, |t| (-8.05, 500.0 + 8_000.0 * t, 60.0)));
}

#[test]
fn far_side_of_the_planet_is_culled() {
    let selection = select(&looking_down(0.0, 0.0, 1.0e7), flat, |t| t.level < 7);
    assert!(
        !selection
            .draw
            .iter()
            .any(|t| t.id.level > 0 && contains(&t.id, 0.0, 179.0))
    );
}

#[test]
fn low_flights_ignore_the_terrain_far_beyond_the_horizon() {
    for latitude in [0.0, -45.0, 88.0] {
        let view = LodView {
            occluder_height_m: -450.0,
            ..looking(latitude, -34.9, 160.0, 88.0)
        };
        let distance = |tile: &DrawTile| {
            Observer::new(view.eye).distance(&view, tile.id, &TileShape::new(tile.id))
        };
        let selection = select(&view, flat, |t| t.level < 7);
        assert!(!selection.draw.is_empty());
        assert!(selection.draw.iter().all(|tile| distance(tile) < 250_000.0));
    }
}

#[test]
fn surroundings_cover_the_tiles_behind_the_camera() {
    let view = LodView {
        capacity: 400,
        ..looking(-8.05, -34.9, 200.0, 85.0)
    };
    let selection = select(&view, flat, |t| t.level < 12);
    let behind = Geodetic::new(-8.10, -34.9, 0.0);
    let is_behind = |tile: &TileId| contains(tile, behind.latitude_deg, behind.longitude_deg);
    assert!(!selection.draw.iter().any(|tile| is_behind(&tile.id)));
    for level in 0..=12 {
        assert!(
            selection
                .kept
                .iter()
                .any(|tile| tile.level == level && is_behind(tile)),
            "{level}"
        );
    }
}

#[test]
fn visible_tiles_are_requested_before_the_surroundings() {
    let view = LodView {
        capacity: 400,
        ..looking(-8.05, -34.9, 200.0, 85.0)
    };
    let loaded = |tile: TileId| flat(tile).filter(|_| tile.level < 11);
    let alone = select(
        &LodView {
            capacity: 0,
            ..view
        },
        loaded,
        |t| t.level < 12,
    );
    let view = LodView {
        capacity: 400,
        ..looking(-8.05, -34.9, 200.0, 85.0)
    };
    let selection = select(&view, loaded, |t| t.level < 12);
    assert!(!alone.missing.is_empty());
    assert!(selection.missing.len() > alone.missing.len());
    assert_eq!(selection.missing[..alone.missing.len()], alone.missing);
}

#[test]
fn surroundings_respect_the_capacity_and_keep_every_parent() {
    let view = LodView {
        capacity: 90,
        ..looking(-8.05, -34.9, 200.0, 85.0)
    };
    let alone = select(
        &LodView {
            capacity: 0,
            ..view
        },
        flat,
        |t| t.level < 12,
    );
    let view = LodView {
        capacity: 90,
        ..looking(-8.05, -34.9, 200.0, 85.0)
    };
    let selection = select(&view, flat, |t| t.level < 12);
    assert!(selection.kept.len() <= alone.kept.len().max(90));
    for tile in &selection.kept {
        assert!(tile.parent().is_none_or(|p| selection.kept.contains(&p)));
    }
}

#[test]
fn a_moving_camera_prepares_the_terrain_ahead() {
    let still = LodView {
        capacity: 4000,
        ..looking(-8.05, -34.9, 200.0, 85.0)
    };
    let ahead = Geodetic::new(-7.5, -34.9, 200.0).to_ecef();
    let finest = |ahead: DVec3| {
        let view = LodView {
            ahead,
            capacity: 4000,
            ..looking(-8.05, -34.9, 200.0, 85.0)
        };
        select(&view, flat, |t| t.level < 12)
            .kept
            .iter()
            .filter(|tile| contains(tile, -7.5, -34.9))
            .map(|tile| tile.level)
            .max()
    };
    assert!(finest(ahead) > finest(still.eye));
}

#[test]
fn simplified_meshes_stay_within_a_pixel_of_the_measured_relief() {
    let tile = TileId::containing(12, -8.05, -34.9);
    let field = Heightfield::from_fn(|column, row| {
        (column as f32 * 0.13).sin() * 40.0 + (row as f32 * 0.09).cos() * 30.0
    });
    let detail = TileDetail::new(tile, &field);
    let view = looking(-8.3, -34.9, 300.0, 88.0);
    let selection = select(
        &view,
        |id| {
            if id == tile {
                Some(TileDetail::new(tile, &field))
            } else {
                flat(id)
            }
        },
        |t| t.level < 12 && contains(&tile, -8.05, -34.9),
    );
    for drawn in selection.draw.iter().filter(|drawn| drawn.id == tile) {
        let step = detail
            .steps
            .iter()
            .find(|step| step.stride == drawn.stride)
            .unwrap();
        assert!(step.peak_error_m <= drawn.tolerance_m);
    }
    assert!(detail.steps.windows(2).all(|pair| {
        pair[0].typical_error_m <= pair[1].typical_error_m
            && pair[0].peak_error_m <= pair[1].peak_error_m
            && pair[0].curve_error_m <= pair[1].curve_error_m
    }));
}
