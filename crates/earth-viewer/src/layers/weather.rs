use std::path::Path;

use earth_core::data_file::DataError;
use earth_core::weather::{Weather, WeatherField, Wind};

pub struct WeatherData {
    current: Option<Weather>,
}

impl WeatherData {
    pub fn open(folder: &Path) -> Result<Self, DataError> {
        let current = folder
            .join("metadata.json")
            .is_file()
            .then(|| Weather::open(folder))
            .transpose()?;
        Ok(Self { current })
    }

    pub fn wind(&self, latitude: f64, longitude: f64) -> Option<(Wind, &str, &str)> {
        let weather = self.current.as_ref()?;
        let origin = weather.metadata().origin(WeatherField::WindEast);
        let wind = weather.wind(latitude, longitude)?;
        Some((wind, origin.valid_time, origin.attribution))
    }
}
