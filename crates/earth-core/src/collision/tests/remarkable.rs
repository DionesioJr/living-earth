use glam::DVec2;

use super::{Footing, Sheet, WALKER, lon_lat, tile, world_of};
use crate::remarkable::Remarkable;

fn pilotis() -> Remarkable {
    let [longitude, latitude] = lon_lat(0.0, 0.0);
    serde_json::from_value(serde_json::json!({
        "name": "teste",
        "anchor": [longitude, latitude],
        "heading": 0.0,
        "base_m": 0.0,
        "parts": [
            {"kind": "box", "material": "matte", "color": "#ffffff", "is_solid": true,
             "lean": -0.5, "u": [-20.0, 20.0], "v": [-10.0, 10.0], "z": [8.0, 20.0]},
            {"kind": "columns", "material": "matte", "color": "#ffffff", "is_solid": true,
             "at": [[0.0, 0.0]], "form": "straight", "z": [0.0, 8.0], "radius": 1.0},
            {"kind": "box", "material": "matte", "color": "#ffffff",
             "u": [-20.0, 20.0], "v": [14.0, 15.0], "z": [0.0, 3.0]}
        ]
    }))
    .unwrap()
}

#[test]
fn walks_under_a_raised_slab_and_is_stopped_only_by_what_is_solid() {
    let building = pilotis();
    let mut sheet = Sheet::new(tile());
    sheet.add_remarkable(tile(), &[&building], &|_, _| 0.0);
    let world = world_of(sheet);
    let under = Footing {
        at: DVec2::new(5.0, 0.0),
        feet: 0.0,
    };
    assert!(world.can_stand(under, WALKER));
    let column = Footing {
        at: DVec2::new(0.0, 0.0),
        feet: 0.0,
    };
    assert!(!world.can_stand(column, WALKER));
    let decoration = Footing {
        at: DVec2::new(14.5, 0.0),
        feet: 0.0,
    };
    assert!(world.can_stand(decoration, WALKER));
    assert!(!world.is_free(glam::DVec3::new(5.0, 0.0, 12.0), WALKER));
    let beyond_base = glam::DVec3::new(5.0, -26.0, 19.0);
    assert!(!world.is_free(beyond_base, WALKER), "the top hangs south");
}
