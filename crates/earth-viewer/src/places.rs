use earth_core::geodesy::Geodetic;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EyeHeight {
    AboveSurface(f64),
    AboveSeaLevel(f64),
}

#[derive(Debug)]
pub struct Place {
    pub name: &'static str,
    pub latitude: f64,
    pub longitude: f64,
    pub height: EyeHeight,
    target: (f64, f64),
    pub pitch: f64,
}

const fn place(
    name: &'static str,
    eye: (f64, f64),
    height: EyeHeight,
    target: (f64, f64),
    pitch: f64,
) -> Place {
    Place {
        name,
        latitude: eye.0,
        longitude: eye.1,
        height,
        target,
        pitch,
    }
}

use EyeHeight::{AboveSeaLevel, AboveSurface};

pub const PLACES: [Place; 11] = [
    place(
        "Fernando de Noronha",
        (-3.795, -32.440),
        AboveSurface(15.0),
        (-3.845, -32.420),
        2.0,
    ),
    place(
        "Recife",
        (-8.060, -34.780),
        AboveSurface(120.0),
        (-8.050, -34.950),
        0.0,
    ),
    place(
        "Rio de Janeiro",
        (-22.985, -43.120),
        AboveSurface(25.0),
        (-22.950, -43.190),
        3.0,
    ),
    place(
        "Himalaia (Everest)",
        (28.137, 86.851),
        AboveSurface(150.0),
        (27.988, 86.925),
        6.0,
    ),
    place(
        "Andes (Aconcágua)",
        (-32.820, -69.940),
        AboveSurface(250.0),
        (-32.653, -70.011),
        6.0,
    ),
    place(
        "Grand Canyon",
        (36.062, -112.108),
        AboveSurface(80.0),
        (36.160, -112.080),
        -7.0,
    ),
    place(
        "Fossa das Marianas",
        (11.080, 142.250),
        AboveSeaLevel(-5_500.0),
        (11.350, 142.200),
        -7.0,
    ),
    place(
        "Monte Fuji",
        (35.090, 138.760),
        AboveSurface(20.0),
        (35.361, 138.727),
        4.0,
    ),
    place(
        "Quilimanjaro",
        (-2.750, 37.290),
        AboveSurface(60.0),
        (-3.067, 37.356),
        4.0,
    ),
    place(
        "Islândia",
        (63.780, -16.550),
        AboveSurface(20.0),
        (64.014, -16.677),
        3.0,
    ),
    place(
        "Antártida",
        (-78.450, -86.700),
        AboveSurface(150.0),
        (-78.525, -85.617),
        5.0,
    ),
];

impl Place {
    pub fn heading(&self) -> f64 {
        let frame = Geodetic::new(self.latitude, self.longitude, 0.0).enu_frame();
        let target = Geodetic::new(self.target.0, self.target.1, 0.0).to_ecef();
        let local = frame.from_ecef(target);
        local.x.atan2(local.y).to_degrees()
    }
}

pub fn search(text: &str) -> Vec<&'static Place> {
    PLACES
        .iter()
        .filter(|place| matches(place.name, text))
        .collect()
}

pub fn matches(name: &str, text: &str) -> bool {
    simplify(name).contains(&simplify(text))
}

fn simplify(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .map(|letter| match letter {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<&str> {
        search(text).iter().map(|place| place.name).collect()
    }

    #[test]
    fn finds_places_without_accents_or_case() {
        assert_eq!(names("NORONHA"), ["Fernando de Noronha"]);
        assert_eq!(names("aconcagua"), ["Andes (Aconcágua)"]);
        assert_eq!(names("antárt"), ["Antártida"]);
        assert_eq!(names("").len(), PLACES.len());
        assert!(names("atlantis").is_empty());
    }

    #[test]
    fn views_face_their_targets() {
        let heading = |name| search(name)[0].heading();
        assert!((heading("fuji") + 6.0).abs() < 4.0);
        assert!((heading("everest") - 156.0).abs() < 4.0);
        assert!((heading("recife") + 87.0).abs() < 5.0);
    }
}
