mod rules;
#[cfg(test)]
mod tests;

pub use self::rules::mix;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    SurfNear,
    SurfFar,
    Water,
    Trees,
    Wind,
    RainLight,
    RainHeavy,
    Birds,
    Kiskadee,
    Thrush,
    Night,
    City,
}

impl Layer {
    pub const COUNT: usize = 12;

    pub const ALL: [Self; Self::COUNT] = [
        Self::SurfNear,
        Self::SurfFar,
        Self::Water,
        Self::Trees,
        Self::Wind,
        Self::RainLight,
        Self::RainHeavy,
        Self::Birds,
        Self::Kiskadee,
        Self::Thrush,
        Self::Night,
        Self::City,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scene {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub altitude_m: f64,
    pub height_above_ground_m: f64,
    pub is_underwater: bool,
    pub sun_elevation_deg: f64,
    pub sea_distance_m: Option<f64>,
    pub water_distance_m: Option<f64>,
    pub is_over_land: bool,
    pub wind_m_s: Option<f64>,
    pub precipitation_mm_h: Option<f64>,
    pub tree_cover: f64,
    pub building_density: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mix([f32; Layer::COUNT]);

impl Mix {
    pub fn gain(&self, layer: Layer) -> f32 {
        self.0[layer as usize]
    }

    pub fn is_silent(&self) -> bool {
        self.0.iter().all(|gain| *gain == 0.0)
    }
}
