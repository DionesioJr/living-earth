use glam::DVec3;

use super::{FLYER, lon_lat, tile, world_of};
use crate::collision::{Sheet, World};
use crate::railways::{Bed, Platform, RailwayTile, Spot, Track, TrackKind};

fn spot(x: f64, y: f64, lift: f64) -> Spot {
    let [longitude, latitude] = lon_lat(x, y);
    [longitude, latitude, lift, -1.0, 0.0]
}

fn world() -> World {
    let content = RailwayTile {
        tracks: vec![Track {
            kind: TrackKind::Subway,
            gauge: 1.6,
            power: None,
            bed: Bed::Deck,
            points: vec![spot(-30.0, 0.0, 5.5), spot(30.0, 0.0, 5.5)],
        }],
        platforms: vec![Platform {
            ring: [(-30.0, 20.0), (30.0, 20.0), (30.0, 28.0), (-30.0, 28.0)]
                .iter()
                .map(|(x, y)| spot(*x, *y, 0.0))
                .collect(),
            height: 1.75,
            edges: Vec::new(),
        }],
        ..RailwayTile::default()
    };
    let mut sheet = Sheet::new(tile());
    sheet.add_railways(tile(), &[content], &|_, _| 1.0);
    world_of(sheet)
}

#[test]
fn the_camera_stops_on_viaducts_and_platforms() {
    let world = world();
    for (y, top) in [(0.0, 1.0 + 5.5), (24.0, 1.0 + 1.75)] {
        let end = world.slide(DVec3::new(3.0, y, 30.0), DVec3::new(3.0, y, 0.5), FLYER);
        assert!(end.z > top, "{y}: {} {top}", end.z);
    }
    let beside = world.slide(
        DVec3::new(3.0, 12.0, 30.0),
        DVec3::new(3.0, 12.0, 0.5),
        FLYER,
    );
    assert!(beside.z < 1.0, "{}", beside.z);
}
