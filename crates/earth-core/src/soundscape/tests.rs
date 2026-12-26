use super::{Layer, Mix, Scene, mix};

fn recife() -> Scene {
    Scene {
        latitude_deg: -8.08,
        longitude_deg: -34.89,
        altitude_m: 5.0,
        height_above_ground_m: 2.0,
        sun_elevation_deg: 50.0,
        is_over_land: true,
        wind_m_s: Some(5.0),
        precipitation_mm_h: Some(0.0),
        ..Scene::default()
    }
}

fn beach() -> Scene {
    Scene {
        sea_distance_m: Some(20.0),
        tree_cover: 0.1,
        building_density: 0.2,
        ..recife()
    }
}

fn forest_at_night() -> Scene {
    Scene {
        sun_elevation_deg: -40.0,
        tree_cover: 0.9,
        ..recife()
    }
}

fn avenue() -> Scene {
    Scene {
        tree_cover: 0.15,
        building_density: 0.9,
        sea_distance_m: Some(3_000.0),
        ..recife()
    }
}

fn audible(mix: &Mix) -> Vec<Layer> {
    Layer::ALL
        .into_iter()
        .filter(|layer| mix.gain(*layer) > 0.0)
        .collect()
}

#[test]
fn beach_by_day_is_led_by_the_surf() {
    let found = mix(&beach());
    assert!(found.gain(Layer::SurfNear) > 0.6);
    assert!(Layer::ALL.iter().all(|layer| {
        *layer == Layer::SurfNear || found.gain(*layer) < found.gain(Layer::SurfNear)
    }));
    assert_eq!(found.gain(Layer::Night), 0.0);
}

#[test]
fn surf_fades_with_the_distance_to_the_sea() {
    let at = |distance| {
        mix(&Scene {
            sea_distance_m: Some(distance),
            ..recife()
        })
    };
    assert!(at(30.0).gain(Layer::SurfNear) > at(200.0).gain(Layer::SurfNear));
    assert_eq!(at(600.0).gain(Layer::SurfNear), 0.0);
    assert!(at(600.0).gain(Layer::SurfFar) > at(1_800.0).gain(Layer::SurfFar));
    assert_eq!(at(3_000.0).gain(Layer::SurfFar), 0.0);
}

#[test]
fn forest_at_night_has_crickets_and_no_birds() {
    let found = mix(&forest_at_night());
    assert!(found.gain(Layer::Night) > 0.3);
    assert!(found.gain(Layer::Trees) > 0.1);
    for layer in [Layer::Birds, Layer::Kiskadee, Layer::Thrush, Layer::City] {
        assert_eq!(found.gain(layer), 0.0, "{layer:?}");
    }
}

#[test]
fn avenue_has_the_city_hum_and_urban_birds() {
    let found = mix(&avenue());
    assert!(found.gain(Layer::City) > 0.35);
    assert!(found.gain(Layer::Kiskadee) > 0.0);
    assert_eq!(found.gain(Layer::SurfNear), 0.0);
}

#[test]
fn only_the_wind_is_left_five_kilometres_up() {
    let found = mix(&Scene {
        altitude_m: 5_000.0,
        height_above_ground_m: 5_000.0,
        sea_distance_m: Some(0.0),
        water_distance_m: Some(0.0),
        tree_cover: 1.0,
        building_density: 1.0,
        precipitation_mm_h: Some(20.0),
        ..recife()
    });
    assert_eq!(audible(&found), [Layer::Wind]);
}

#[test]
fn space_and_underwater_are_silent() {
    let space = Scene {
        altitude_m: 400_000.0,
        height_above_ground_m: 400_000.0,
        ..beach()
    };
    let under = Scene {
        is_underwater: true,
        ..beach()
    };
    assert!(mix(&space).is_silent());
    assert!(mix(&under).is_silent());
}

#[test]
fn rain_follows_the_forecast_and_quiets_the_birds() {
    let raining = |rate| {
        mix(&Scene {
            precipitation_mm_h: rate,
            tree_cover: 0.5,
            ..recife()
        })
    };
    assert_eq!(raining(None).gain(Layer::RainLight), 0.0);
    assert_eq!(raining(Some(0.0)).gain(Layer::RainLight), 0.0);
    assert!(raining(Some(1.0)).gain(Layer::RainLight) > 0.4);
    assert_eq!(raining(Some(1.0)).gain(Layer::RainHeavy), 0.0);
    assert!(raining(Some(15.0)).gain(Layer::RainHeavy) > 0.8);
    assert_eq!(raining(Some(15.0)).gain(Layer::Birds), 0.0);
}

#[test]
fn without_a_forecast_the_wind_is_silent() {
    let found = mix(&Scene {
        wind_m_s: None,
        tree_cover: 1.0,
        ..recife()
    });
    assert_eq!(found.gain(Layer::Wind), 0.0);
    assert_eq!(found.gain(Layer::Trees), 0.0);
}

#[test]
fn brazilian_songbirds_are_not_heard_far_from_home() {
    let found = mix(&Scene {
        latitude_deg: 48.8,
        longitude_deg: 2.3,
        tree_cover: 0.8,
        ..recife()
    });
    assert_eq!(found.gain(Layer::Kiskadee), 0.0);
    assert_eq!(found.gain(Layer::Birds), 0.0);
}

#[test]
fn a_small_step_never_jumps() {
    let mut previous = mix(&beach());
    for step in 1..2_000 {
        let height = 2.0 * 1.006_f64.powi(step);
        let next = mix(&Scene {
            altitude_m: height,
            height_above_ground_m: height,
            ..beach()
        });
        for layer in Layer::ALL {
            let jump = (next.gain(layer) - previous.gain(layer)).abs();
            assert!(jump < 0.03, "{layer:?} at {height} m: {jump}");
        }
        previous = next;
    }
}
