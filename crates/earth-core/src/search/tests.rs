use std::time::Instant;

use super::*;
use crate::data_file::tests::{Folder, deflate, real_data};

const LINES: &str = "Paulista\tPE\tcity\t342167\t613\t-7.94\t-34.87\tpaulista\tpe pernambuco brasil
Paulista\tPB\tcity\t11834\t470\t-6.59\t-37.62\tpaulista\tpb paraiba brasil
Paulistana\tPI\tcity\t20000\t490\t-8.14\t-41.15\tpaulistana\tpi piaui brasil
Boa Vista Paulista\tSP\tlocality\t0\t900\t-22.0\t-47.0\tboa vista paulista\tsp sao paulo brasil
Boa Viagem\tRecife, PE\tneighbourhood\t0\t340\t-8.12\t-34.9\tboa viagem\trecife pe pernambuco brasil
São Paulo\tSP\tcity\t12000000\t768\t-23.55\t-46.63\tsao paulo\tsp sao paulo brasil
Londres\tInglaterra, Reino Unido\tcity\t8000000\t690\t51.5\t-0.12\tlondres;london\tinglaterra reino unido
";

fn sample() -> SearchIndex {
    let folder = Folder::new();
    folder.write(
        "metadata.json",
        br#"{"attribution":"a","encoding":"zlib-tsv"}"#,
    );
    folder.write("places.bin", &deflate(LINES.as_bytes()));
    SearchIndex::open(&folder.0, &Default::default())
        .unwrap()
        .unwrap()
}

fn shown(index: &SearchIndex, query: &str) -> Vec<String> {
    index
        .find(query, 10)
        .iter()
        .map(|found| format!("{}, {}", found.name, found.region))
        .collect()
}

#[test]
fn orders_exact_then_start_then_other_words() {
    assert_eq!(
        shown(&sample(), "PAULISTA"),
        [
            "Paulista, PE",
            "Paulista, PB",
            "Paulistana, PI",
            "Boa Vista Paulista, SP"
        ]
    );
}

#[test]
fn accepts_accents_punctuation_context_and_other_names() {
    let index = sample();
    assert_eq!(shown(&index, "paulista, pb")[0], "Paulista, PB");
    assert_eq!(shown(&index, "sao paulo")[0], "São Paulo, SP");
    assert_eq!(shown(&index, "SÃO PAU")[0], "São Paulo, SP");
    assert_eq!(
        shown(&index, "boa viagem recife"),
        ["Boa Viagem, Recife, PE"]
    );
    assert_eq!(
        shown(&index, "london"),
        ["Londres, Inglaterra, Reino Unido"]
    );
    assert!(shown(&index, "atlantis").is_empty());
    assert!(shown(&index, "pe").is_empty());
    assert!(shown(&index, " , ").is_empty());
}

#[test]
fn reads_every_field() {
    let found = &sample().find("boa viagem", 1)[0];
    assert_eq!(found.kind, FoundKind::Neighbourhood);
    assert_eq!((found.latitude, found.longitude), (-8.12, -34.9));
}

#[test]
fn a_folder_without_index_is_not_an_error() {
    assert!(
        SearchIndex::open(&Folder::new().0, &Default::default())
            .unwrap()
            .is_none()
    );
}

#[test]
#[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
fn real_index_finds_places_fast() {
    let started = Instant::now();
    let index = SearchIndex::open(&real_data().join("places/search"), &Default::default())
        .unwrap()
        .unwrap();
    println!("carga: {:?}", started.elapsed());
    for query in [
        "recife",
        "paulista",
        "paulista, pb",
        "recife pe",
        "boa viagem",
        "boa viagem recife",
        "sao paulo",
        "natal",
        "paris",
    ] {
        let started = Instant::now();
        let found = index.find(query, 10);
        println!("{query}: {:?}", started.elapsed());
        for place in &found {
            println!(
                "    {}, {} ({})",
                place.name,
                place.region,
                place.kind.word()
            );
        }
        assert!(!found.is_empty(), "{query}");
    }
    let mut slowest = std::time::Duration::ZERO;
    for query in [
        "s",
        "sa",
        "sao ",
        "sao p",
        "p",
        "pa",
        "santa maria",
        "sao j",
        "de",
    ] {
        let fastest = (0..3)
            .map(|_| {
                let started = Instant::now();
                index.find(query, 10);
                started.elapsed()
            })
            .min()
            .unwrap();
        println!("digitando {query:?}: {fastest:?}");
        slowest = slowest.max(fastest);
    }
    if !cfg!(debug_assertions) {
        assert!(slowest.as_millis() < 10, "{slowest:?}");
    }
}
