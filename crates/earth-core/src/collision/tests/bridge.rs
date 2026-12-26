use glam::{DVec2, DVec3};

use super::{FLYER, WALKER, lon_lat, tile, world_of};
use crate::city_details::{Bridge, BridgeStyle, DetailTile, Pier};
use crate::collision::{Footing, Sheet, World};

fn bridge(style: BridgeStyle) -> World {
    let ring = [(-30.0, -5.0), (30.0, -5.0), (30.0, 5.0), (-30.0, 5.0)];
    let content = DetailTile {
        bridges: vec![Bridge {
            home: true,
            style,
            rings: vec![ring.iter().map(|(x, y)| lon_lat(*x, *y)).collect()],
            axis: [lon_lat(-30.0, 0.0), lon_lat(30.0, 0.0)],
            piers: vec![Pier {
                point: lon_lat(0.0, 0.0),
                along_m: 30.0,
                width_m: 9.0,
            }],
        }],
        ..DetailTile::default()
    };
    let mut sheet = Sheet::new(tile());
    sheet.add_details(tile(), &content, &|_, _| 1.0);
    world_of(sheet)
}

fn across(world: &World, from: DVec2, step: DVec2, frames: usize) -> Vec<Footing> {
    let water = |_: DVec2| 0.0;
    let mut here = Footing {
        at: from,
        feet: 0.0,
    };
    (0..frames)
        .map(|_| {
            here = world.walk(here, here.at + step, WALKER, &water);
            let feet = world.support(here.at, here.feet, 0.0, WALKER);
            here.feet = feet;
            here
        })
        .collect()
}

#[test]
fn the_deck_is_walked_from_one_bank_to_the_other() {
    for style in [
        BridgeStyle::Plain,
        BridgeStyle::Nassau,
        BridgeStyle::Lattice,
    ] {
        let world = bridge(style);
        let path = across(&world, DVec2::new(-36.0, 0.0), DVec2::new(0.25, 0.0), 288);
        let middle = &path[143];
        assert!(
            middle.feet > 3.0,
            "{style:?}: {} {}",
            middle.at,
            middle.feet
        );
        let end = path.last().unwrap();
        assert!(end.at.x > 35.0, "{style:?}: {}", end.at);
        assert!(end.feet < 0.5, "{style:?}: {}", end.feet);
    }
}

#[test]
fn the_rails_keep_the_walker_on_the_deck() {
    for style in [
        BridgeStyle::Plain,
        BridgeStyle::Nassau,
        BridgeStyle::Lattice,
    ] {
        let world = bridge(style);
        let start = DVec2::new(-12.0, 0.0);
        let feet = world.support(start, 20.0, 0.0, WALKER);
        for degrees in [30.0_f64, 75.0, 90.0, 110.0, -90.0] {
            let angle = degrees.to_radians();
            let step = DVec2::new(angle.cos(), angle.sin()) * 0.3;
            let mut here = Footing { at: start, feet };
            for _ in 0..50 {
                here = world.walk(here, here.at + step, WALKER, &|_| 0.0);
                assert!(here.at.y.abs() < 5.0, "{style:?} {degrees}: {}", here.at);
            }
        }
    }
}

#[test]
fn flight_passes_under_the_deck_and_never_through_it() {
    let world = bridge(BridgeStyle::Plain);
    let under = DVec3::new(-14.0, -20.0, 1.5);
    let out = world.slide(under, under + DVec3::new(0.0, 40.0, 0.0), FLYER);
    assert!(out.y > 19.9, "{out}");
    let over = DVec3::new(-14.0, 0.0, 30.0);
    let down = world.slide(over, DVec3::new(-14.0, 0.0, -2.0), FLYER);
    assert!(down.z > 3.0, "{down}");
    let pier = DVec3::new(-10.0, 0.0, 1.0);
    let stopped = world.slide(pier, DVec3::new(10.0, 0.0, 1.0), FLYER);
    assert!(stopped.x < -1.0, "{stopped}");
}
