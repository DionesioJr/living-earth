use earth_core::time::Instant;
use earth_core::weather::clouds::{CloudForecast, Column, Genus, Layer};

use crate::format::number;

const ABSENT_BELOW: f64 = 0.02;

fn date_text(instant: Instant) -> String {
    let civil = instant.civil();
    format!(
        "{:02}/{:02} {:02}:{:02} UTC",
        civil.day, civil.month, civil.hour, civil.minute
    )
}

fn layer_text(name: &str, layer: Layer, genus: Genus, shows_top: bool) -> String {
    if layer.cover < ABSENT_BELOW {
        return format!("{name} nenhuma");
    }
    let base = number(layer.base_m / 1000.0, 1);
    let height = if shows_top {
        format!("de {base} a {} km", number(layer.top_m / 1000.0, 1))
    } else {
        format!("a {base} km")
    };
    format!(
        "{name} {:.0}% {} {height}",
        layer.cover * 100.0,
        genus.name()
    )
}

pub fn describe(sky: &Column) -> String {
    [
        layer_text("baixas", sky.low, sky.low_genus(), true),
        layer_text("médias", sky.middle, sky.middle_genus(), false),
        layer_text("altas", sky.high, sky.high_genus(), false),
    ]
    .join("; ")
}

pub fn text(
    forecast: &CloudForecast,
    now: Instant,
    latitude: f64,
    longitude: f64,
) -> (String, bool) {
    let Some(moment) = forecast.moment(now) else {
        let text = format!(
            "Nuvens escondidas: previsão NOAA salva só de {} a {}. Atualize com: uv run pipelines/weather/update.py",
            date_text(forecast.first_time()),
            date_text(forecast.last_time())
        );
        return (text, true);
    };
    let sky = forecast.column(moment, latitude, longitude);
    let text = format!(
        "Nuvens (NOAA, {}): {}. Forma de cada nuvem ilustrativa",
        date_text(now),
        describe(&sky)
    );
    (text, false)
}
