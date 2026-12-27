use super::*;

const REACHES_M: [f64; 2] = [2_000.0, 20_000.0];

#[test]
fn nearest_tiles_come_first_with_full_detail() {
    let eye = Geodetic::new(-8.12, -34.899, 300.0).to_ecef();
    let nearby = nearby_tiles(LEVEL, eye, &REACHES_M, |_| true);
    assert_eq!(nearby[0].0, TileId::containing(LEVEL, -8.12, -34.899));
    assert_eq!(detail_at(&REACHES_M, nearby[0].1), Some(0));
    assert!(nearby.is_sorted_by(|a, b| a.1 <= b.1));
    assert!(nearby.last().unwrap().1 > REACHES_M[1]);
}

#[test]
fn uses_the_closest_version_already_loaded() {
    let choose =
        |wanted, loaded: &[usize]| best_version(wanted, 4, |detail| loaded.contains(&detail));
    assert_eq!(choose(Some(1), &[0, 1, 2]), Some(1));
    assert_eq!(choose(Some(2), &[0, 1, 3]), Some(1));
    assert_eq!(choose(Some(0), &[2, 3]), Some(2));
    assert_eq!(choose(None, &[0, 3]), Some(3));
    assert_eq!(choose(Some(1), &[]), None);
}

type Loaded = HashMap<Job, Version<()>>;

fn a_tile() -> TileId {
    TileId::containing(LEVEL, -8.12, -34.899)
}

fn version(bytes: u64) -> Version<()> {
    Version {
        block: Some(()),
        bytes,
        last_used: 0,
        is_held: false,
    }
}

fn frame(versions: &mut Loaded, nearby: &[(TileId, f64)], scale: f64) -> Plan {
    let reaches = REACHES_M.map(|reach| reach * scale);
    plan(nearby, &reaches, versions, 1_000)
}

#[test]
fn detail_never_gets_worse_while_the_eye_goes_back_and_forth() {
    let mut versions = Loaded::new();
    let mut waiting = None;
    let mut finest = usize::MAX;
    let distances = [3_000.0, 3_000.0, 1_900.0, 1_900.0, 1_900.0, 2_100.0];
    let climbing = [9_000.0, 2_100.0, 1_900.0, 3_000.0, 1_500.0, 15_000.0];
    for distance in distances.into_iter().chain(climbing) {
        if let Some(job) = waiting {
            versions.insert(job, version(1));
        }
        let planned = frame(&mut versions, &[(a_tile(), distance)], 1.0);
        waiting = planned.jobs.first().copied();
        if let Some(&(_, detail)) = planned.chosen.first() {
            assert!(detail <= finest, "{distance}: {detail} after {finest}");
            finest = detail;
        }
    }
    assert_eq!(finest, 0);
}

#[test]
fn a_quality_reduction_releases_the_held_detail() {
    let mut versions = Loaded::new();
    versions.insert((a_tile(), 0), version(1));
    versions.insert((a_tile(), 1), version(1));
    let nearby = [(a_tile(), 1_900.0)];
    assert_eq!(frame(&mut versions, &nearby, 1.0).chosen, [(a_tile(), 0)]);
    assert_eq!(frame(&mut versions, &nearby, 0.7).chosen, [(a_tile(), 0)]);
    release(&mut versions);
    assert_eq!(frame(&mut versions, &nearby, 0.7).chosen, [(a_tile(), 1)]);
    assert_eq!(frame(&mut versions, &nearby, 0.7).chosen, [(a_tile(), 1)]);
}

#[test]
fn held_detail_never_exceeds_the_cache() {
    let other = a_tile().neighbor(1, 0).unwrap();
    let mut versions = Loaded::new();
    for tile in [a_tile(), other] {
        versions.insert((tile, 0), version(600));
        versions.insert((tile, 1), version(100));
    }
    frame(&mut versions, &[(a_tile(), 1_000.0)], 1.0);
    frame(&mut versions, &[(other, 1_000.0)], 1.0);
    let planned = frame(&mut versions, &[(a_tile(), 5_000.0), (other, 6_000.0)], 1.0);
    assert_eq!(planned.chosen, [(a_tile(), 0), (other, 1)]);
}

#[test]
fn nothing_is_wanted_from_space() {
    let eye = Geodetic::new(-8.12, -34.899, 100_000.0).to_ecef();
    assert!(nearby_tiles(LEVEL, eye, &REACHES_M, |_| true).is_empty());
    assert_eq!(detail_at(&REACHES_M, 100_000.0), None);
}
