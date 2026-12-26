use glam::DVec2;

use super::{lon_lat, tile, world_of};
use crate::city_details::{DetailTile, Floor, FloorKind};
use crate::collision::Sheet;
use crate::streets::drawn_lift_m;
use crate::vector_tiles::{Street, StreetClass, StreetMarks};

fn street(bridge: bool) -> Street {
    Street {
        id: 1,
        name: None,
        class: StreetClass::Primary,
        bridge,
        tunnel: false,
        oneway: false,
        layer: 0,
        source_width_m: Some(10.0),
        points: vec![lon_lat(-60.0, 0.0), lon_lat(60.0, 0.0)],
        marks: StreetMarks::default(),
        axis: Vec::new(),
        before: None,
        after: None,
    }
}

fn paved(streets: &[Street], ground: &dyn Fn(f64, f64) -> f64) -> crate::collision::World {
    let mut sheet = Sheet::new(tile());
    sheet.add_streets(tile(), streets, ground);
    world_of(sheet)
}

#[test]
fn feet_rest_on_the_asphalt_and_not_on_the_terrain_below_it() {
    let world = paved(&[street(false)], &|_, _| 5.0);
    let asphalt = world.pavement(DVec2::new(3.0, 2.0)).unwrap();
    assert!(asphalt > 5.35 && asphalt < 5.75, "{asphalt}");
    assert!(drawn_lift_m(0) >= 0.35);
    assert_eq!(world.pavement(DVec2::new(3.0, 9.0)), None);
}

#[test]
fn a_street_across_a_slope_holds_both_kerbs_at_the_same_height() {
    let world = paved(&[street(false)], &|latitude, _| {
        (latitude - lon_lat(0.0, 0.0)[1]) * 110_600.0 * 0.2
    });
    let [low, high] = [-4.0, 4.0].map(|side| world.pavement(DVec2::new(0.0, side)).unwrap());
    assert!((low - high).abs() < 0.05, "{low} {high}");
    assert!(low > 0.3);
}

#[test]
fn nobody_is_lifted_to_a_bridge_overhead() {
    let world = paved(&[street(true)], &|_, _| 5.0);
    assert_eq!(world.pavement(DVec2::ZERO), None);
}

#[test]
fn feet_rest_on_the_floors_of_the_city() {
    let ring = [(-9.0, -9.0), (9.0, -9.0), (9.0, 9.0), (-9.0, 9.0)].map(|(x, y)| lon_lat(x, y));
    let content = DetailTile {
        floors: vec![Floor {
            kind: FloorKind::Plaza,
            order: 0,
            rings: vec![ring.to_vec()],
        }],
        ..DetailTile::default()
    };
    let mut sheet = Sheet::new(tile());
    sheet.add_floors(tile(), &content, &|_, _| 2.0);
    let height = world_of(sheet).pavement(DVec2::new(1.0, 1.0)).unwrap();
    assert!((height - 2.44).abs() < 0.02, "{height}");
}
