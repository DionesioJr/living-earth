use earth_core::solar::Body;
use glam::Vec3;

pub const SATURN_RING_OUTER_M: f64 = 136_775_000.0;

pub fn name(body: Body) -> &'static str {
    match body {
        Body::Sun => "Sol",
        Body::Mercury => "Mercúrio",
        Body::Venus => "Vênus",
        Body::Earth => "Terra",
        Body::Mars => "Marte",
        Body::Jupiter => "Júpiter",
        Body::Saturn => "Saturno",
        Body::Uranus => "Urano",
        Body::Neptune => "Netuno",
        Body::Moon => "Lua",
    }
}

pub fn color(body: Body) -> Vec3 {
    match body {
        Body::Sun => Vec3::new(1.0, 0.85, 0.45),
        Body::Mercury => Vec3::new(0.32, 0.29, 0.27),
        Body::Venus => Vec3::new(0.80, 0.62, 0.32),
        Body::Earth => Vec3::new(0.12, 0.40, 0.90),
        Body::Mars => Vec3::new(0.65, 0.20, 0.08),
        Body::Jupiter => Vec3::new(0.62, 0.42, 0.26),
        Body::Saturn => Vec3::new(0.74, 0.58, 0.32),
        Body::Uranus => Vec3::new(0.35, 0.70, 0.75),
        Body::Neptune => Vec3::new(0.12, 0.24, 0.78),
        Body::Moon => Vec3::new(0.40, 0.40, 0.40),
    }
}

pub fn from_key(key: &str) -> Option<Body> {
    Some(match key {
        "0" => Body::Sun,
        "1" => Body::Mercury,
        "2" => Body::Venus,
        "3" => Body::Earth,
        "4" => Body::Mars,
        "5" => Body::Jupiter,
        "6" => Body::Saturn,
        "7" => Body::Uranus,
        "8" => Body::Neptune,
        "9" => Body::Moon,
        _ => return None,
    })
}

pub fn from_option(name: &str) -> Option<Body> {
    Some(match name {
        "sun" => Body::Sun,
        "mercury" => Body::Mercury,
        "venus" => Body::Venus,
        "earth" => Body::Earth,
        "mars" => Body::Mars,
        "jupiter" => Body::Jupiter,
        "saturn" => Body::Saturn,
        "uranus" => Body::Uranus,
        "neptune" => Body::Neptune,
        "moon" => Body::Moon,
        _ => return None,
    })
}
