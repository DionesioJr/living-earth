use std::fmt::Write;

use super::normalize;
use crate::landmarks::{Landmark, LandmarkKind, Landmarks};

const LEAST_SCORE: u16 = 40;

pub(super) fn append(text: &mut String, landmarks: &Landmarks) {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for place in &landmarks.places {
        let Landmark {
            name,
            area,
            kind,
            latitude,
            longitude,
            ..
        } = place;
        let context = normalize(&format!("{area} PE Pernambuco Brasil"));
        let _ = writeln!(
            text,
            "{name}\t{area}\t{}\t0\t{}\t{latitude}\t{longitude}\t{}\t{context}",
            code(*kind),
            score(place),
            normalize(name),
        );
    }
}

fn score(place: &Landmark) -> u16 {
    let base = match place.kind {
        LandmarkKind::Sight => 170,
        LandmarkKind::Hospital | LandmarkKind::Shopping => 140,
        LandmarkKind::School | LandmarkKind::Square | LandmarkKind::Church => 90,
        LandmarkKind::Restaurant | LandmarkKind::Shop | LandmarkKind::Hotel => LEAST_SCORE,
    };
    base + u16::from(place.prominence)
}

fn code(kind: LandmarkKind) -> &'static str {
    match kind {
        LandmarkKind::Sight => "landmark",
        LandmarkKind::Hospital => "hospital",
        LandmarkKind::Shopping => "shopping",
        LandmarkKind::School => "school",
        LandmarkKind::Square => "square",
        LandmarkKind::Church => "church",
        LandmarkKind::Restaurant => "restaurant",
        LandmarkKind::Shop => "shop",
        LandmarkKind::Hotel => "hotel",
    }
}

#[cfg(test)]
mod tests {
    use super::super::{FoundKind, SearchIndex};
    use super::*;

    #[test]
    fn known_places_are_found_by_name_and_neighbourhood() {
        let landmarks = Landmarks {
            attributions: Vec::new(),
            places: vec![Landmark {
                name: "Paço do Frevo".to_owned(),
                area: "Recife".to_owned(),
                kind: LandmarkKind::Sight,
                prominence: 90,
                latitude: -8.0614,
                longitude: -34.8716,
            }],
        };
        let mut text = String::new();
        append(&mut text, &landmarks);
        let index = SearchIndex::parse(String::new(), text).unwrap();
        for query in ["paco", "frevo recife"] {
            let found = index.find(query, 5);
            assert_eq!(found[0].name, "Paço do Frevo", "{query}");
            assert_eq!(found[0].kind, FoundKind::Landmark(LandmarkKind::Sight));
        }
    }
}
