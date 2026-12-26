use super::{Layer, Mix, Scene};

const SPACE_FROM_M: f64 = 12_000.0;
const SPACE_M: f64 = 30_000.0;
const TROPICS_DEG: f64 = 35.0;
const BRAZIL_WEST_DEG: f64 = -74.0;
const BRAZIL_EAST_DEG: f64 = -34.0;
const BRAZIL_SOUTH_DEG: f64 = -34.0;
const BRAZIL_NORTH_DEG: f64 = 6.0;
const AUDIBLE: f64 = 0.005;

pub fn mix(scene: &Scene) -> Mix {
    let mut gains = [0.0; Layer::COUNT];
    let air = 1.0 - smoothstep(SPACE_FROM_M, SPACE_M, scene.altitude_m);
    if scene.is_underwater || air <= 0.0 {
        return Mix(gains);
    }
    for (layer, gain) in Layer::ALL.into_iter().zip(&mut gains) {
        let value = (level(layer) * presence(layer, scene) * air).clamp(0.0, 1.0);
        *gain = if value < AUDIBLE { 0.0 } else { value as f32 };
    }
    Mix(gains)
}

fn level(layer: Layer) -> f64 {
    match layer {
        Layer::SurfNear => 0.9,
        Layer::SurfFar => 0.55,
        Layer::Water => 0.5,
        Layer::Trees => 0.65,
        Layer::Wind => 0.8,
        Layer::RainLight => 0.6,
        Layer::RainHeavy => 0.9,
        Layer::Birds => 0.45,
        Layer::Kiskadee => 0.3,
        Layer::Thrush => 0.3,
        Layer::Night => 0.45,
        Layer::City => 0.5,
    }
}

fn presence(layer: Layer, scene: &Scene) -> f64 {
    let height = scene.height_above_ground_m.max(0.0);
    let wind = scene.wind_m_s.unwrap_or(0.0).max(0.0);
    let rain = scene.precipitation_mm_h.unwrap_or(0.0).max(0.0);
    let trees = scene.tree_cover.clamp(0.0, 1.0);
    let city = scene.building_density.clamp(0.0, 1.0);
    let day = smoothstep(-6.0, 6.0, scene.sun_elevation_deg);
    let is_tropical = scene.latitude_deg.abs() < TROPICS_DEG;
    let dry = 1.0 - smoothstep(0.3, 4.0, rain);
    let fauna = |silent_above_m: f64| {
        if is_tropical && scene.is_over_land {
            fade(height, 15.0, silent_above_m) * dry
        } else {
            0.0
        }
    };
    let near = |distance: Option<f64>, full_m: f64, silent_m: f64| {
        distance.map_or(0.0, |metres| {
            fade(metres.hypot(height), full_m, silent_m) * fade(height, 100.0, 900.0)
        })
    };
    let surge = 0.7 + 0.3 * smoothstep(2.0, 12.0, wind);
    let songbird = || {
        let is_home = (BRAZIL_WEST_DEG..=BRAZIL_EAST_DEG).contains(&scene.longitude_deg)
            && (BRAZIL_SOUTH_DEG..=BRAZIL_NORTH_DEG).contains(&scene.latitude_deg);
        let habitat = (trees * 1.6 + city * 0.4).clamp(0.0, 1.0);
        if is_home {
            day * habitat * fauna(120.0)
        } else {
            0.0
        }
    };
    match layer {
        Layer::SurfNear => near(scene.sea_distance_m, 40.0, 450.0) * surge,
        Layer::SurfFar => {
            let rises = scene
                .sea_distance_m
                .map_or(0.0, |metres| smoothstep(40.0, 300.0, metres.hypot(height)));
            near(scene.sea_distance_m, 300.0, 2_500.0) * rises * surge
        }
        Layer::Water => near(scene.water_distance_m, 15.0, 180.0),
        Layer::Trees => trees.sqrt() * smoothstep(0.5, 10.0, wind) * fade(height, 25.0, 180.0),
        Layer::Wind => {
            let shelter = (1.0 - 0.6 * trees) * (1.0 - 0.5 * city);
            let open = shelter + (1.0 - shelter) * smoothstep(20.0, 250.0, height);
            let aloft = 0.55 * smoothstep(40.0, 1_000.0, height);
            let breeze = smoothstep(1.0, 14.0, wind);
            if scene.wind_m_s.is_some() {
                (breeze * open).max(aloft * (0.5 + 0.5 * breeze))
            } else {
                0.0
            }
        }
        Layer::RainLight => {
            smoothstep(0.05, 1.0, rain)
                * (1.0 - 0.8 * smoothstep(2.5, 10.0, rain))
                * fade(height, 100.0, 1_500.0)
        }
        Layer::RainHeavy => smoothstep(2.5, 10.0, rain) * fade(height, 100.0, 1_500.0),
        Layer::Birds => day * (0.1 + 0.9 * trees) * (1.0 - 0.7 * city) * fauna(200.0),
        Layer::Kiskadee | Layer::Thrush => songbird(),
        Layer::Night => (1.0 - day) * (0.25 + 0.75 * trees) * (1.0 - 0.7 * city) * fauna(150.0),
        Layer::City => city * fade(height, 80.0, 900.0) * (0.55 + 0.45 * day),
    }
}

fn fade(value: f64, full_below: f64, silent_above: f64) -> f64 {
    let ratio = (value.max(full_below) / full_below).ln() / (silent_above / full_below).ln();
    1.0 - smoothstep(0.0, 1.0, ratio)
}

fn smoothstep(start: f64, end: f64, value: f64) -> f64 {
    let t = ((value - start) / (end - start)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
