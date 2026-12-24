use earth_core::solar::ASTRONOMICAL_UNIT_M;

pub fn number(value: f64, decimals: usize) -> String {
    let text = format!("{:.decimals$}", value.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut result = String::new();
    if value < 0.0 && text.chars().any(|c| c.is_ascii_digit() && c != '0') {
        result.push('-');
    }
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            result.push('.');
        }
        result.push(digit);
    }
    if !fraction.is_empty() {
        result.push(',');
        result.push_str(fraction);
    }
    result
}

pub fn distance(metres: f64) -> String {
    match metres.abs() {
        d if d < 10_000.0 => format!("{} m", number(metres, 0)),
        d if d < 1.0e6 => format!("{} km", number(metres / 1.0e3, 1)),
        d if d < 1.0e9 => format!("{} km", number(metres / 1.0e3, 0)),
        d if d < 0.1 * ASTRONOMICAL_UNIT_M => {
            format!("{} milhões de km", number(metres / 1.0e9, 2))
        }
        _ => format!("{} UA", number(metres / ASTRONOMICAL_UNIT_M, 2)),
    }
}

pub fn coordinates(latitude: f64, longitude: f64) -> String {
    let north_south = if latitude < 0.0 { "S" } else { "N" };
    let east_west = if longitude < 0.0 { "O" } else { "L" };
    format!(
        "{}° {north_south}, {}° {east_west}",
        number(latitude.abs(), 4),
        number(longitude.abs(), 4)
    )
}

pub fn elevation(metres: f64) -> String {
    if metres < 0.0 {
        format!("Altitude: {} m abaixo do nível do mar", number(-metres, 0))
    } else {
        format!("Altitude: {} m", number(metres, 0))
    }
}

pub fn parse_destination(text: &str) -> Result<(f64, f64, Option<f64>), String> {
    let spaced: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ';')
        .map(|token| token.trim_matches(','))
        .filter(|token| !token.is_empty())
        .collect();
    let tokens: Vec<String> = if spaced.len() > 1 {
        spaced.iter().map(|token| token.replace(',', ".")).collect()
    } else {
        text.split(',')
            .map(|token| token.trim().to_owned())
            .collect()
    };
    let values: Vec<f64> = tokens
        .iter()
        .map(|token| token.parse().ok().filter(|value: &f64| value.is_finite()))
        .collect::<Option<_>>()
        .ok_or("Use: latitude longitude altitude, por exemplo -8,05 -34,9 20000")?;
    match values[..] {
        [latitude, longitude] => check_destination(latitude, longitude, None),
        [latitude, longitude, altitude] => check_destination(latitude, longitude, Some(altitude)),
        _ => Err("Informe latitude, longitude e, se quiser, altitude em metros".to_owned()),
    }
}

pub fn check_destination(
    latitude: f64,
    longitude: f64,
    altitude: Option<f64>,
) -> Result<(f64, f64, Option<f64>), String> {
    if !(-90.0..=90.0).contains(&latitude) {
        return Err("A latitude deve ficar entre -90 e 90".to_owned());
    }
    if !(-180.0..=180.0).contains(&longitude) {
        return Err("A longitude deve ficar entre -180 e 180".to_owned());
    }
    if altitude.is_some_and(|value| !(-11_000.0..=1.4e13).contains(&value)) {
        return Err("A altitude deve ficar entre -11000 e 14000000000000 metros".to_owned());
    }
    Ok((latitude, longitude, altitude))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_in_brazilian_portuguese() {
        assert_eq!(number(1_234_567.891, 2), "1.234.567,89");
        assert_eq!(number(-0.001, 1), "0,0");
        assert_eq!(number(-12.0, 0), "-12");
        assert_eq!(coordinates(-8.05, -34.9), "8,0500° S, 34,9000° O");
        assert_eq!(
            elevation(-10_900.0),
            "Altitude: 10.900 m abaixo do nível do mar"
        );
    }

    #[test]
    fn parses_typed_coordinates() {
        let recife = Ok((-8.05, -34.9, None));
        for text in [
            "-8.05 -34.9",
            "-8,05 -34,9",
            "-8.05,-34.9",
            "-8.05, -34.9",
            "-8,05; -34,9",
        ] {
            assert_eq!(parse_destination(text), recife, "{text}");
        }
        assert_eq!(
            parse_destination("10 20 5000"),
            Ok((10.0, 20.0, Some(5000.0)))
        );
        for text in ["", "10", "91 0", "0 181", "a b", "NaN 0"] {
            assert!(parse_destination(text).is_err(), "{text}");
        }
    }
}
