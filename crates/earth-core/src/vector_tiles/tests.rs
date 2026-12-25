use super::*;
use crate::data_file::tests::{Folder, deflate, real_data};

const STREETS: &str = r#"{"streets":[
    {"id":174874801,"name":"Avenida Boa Viagem","class":"primary","bridge":false,"tunnel":false,"oneway":true,"layer":0,"width":null,"points":[[-34.9,-8.12],[-34.89,-8.11]]},
    {"id":2,"name":null,"class":"service","bridge":true,"tunnel":false,"oneway":false,"layer":1,"width":170.0,"points":[[-34.9,-8.12],[-34.89,-8.11]]},
    {"id":3,"name":null,"class":"novidade","bridge":false,"tunnel":false,"oneway":false,"layer":0,"width":4.0,"points":[[-34.9,-8.12],[-34.89,-8.11]]}
],"places":[{"id":9,"name":"Boa Viagem","kind":"suburb","point":[-34.9033955,-8.1235027]}]}"#;
const RIVERS: &str = r#"{"rivers":[{"id":1,"name":"Rio Capibaribe","class":"river","rank":1,"points":[[-34.9,-8.05],[-34.89,-8.06]]}],
    "areas":[{"id":2,"name":null,"class":"lake","rings":[[[-34.9,-8.0],[-34.8,-8.0],[-34.8,-8.1],[-34.9,-8.0]]]}]}"#;

fn place(id: i64, name: &str, kind: PlaceKind, longitude: f64) -> Place {
    Place {
        id,
        name: name.to_owned(),
        kind,
        point: [longitude, 0.0],
    }
}

fn write_streets(folder: &Folder, content: &[u8]) -> TileId {
    let tile = TileId::containing(14, -8.119, -34.898);
    folder.write(
        "recife/streets/metadata.json",
        br#"{"source":"s","attribution":"a","license":"l","level":14,"encoding":"zlib-json"}"#,
    );
    folder.write(
        &format!("recife/streets/{}/{}.bin", tile.x, tile.y),
        content,
    );
    tile
}

#[test]
fn reads_streets_and_places() {
    let folder = Folder::new();
    let tile = write_streets(&folder, &deflate(STREETS.as_bytes()));
    let store = StreetStore::open(&folder.0).unwrap();
    let mut content = store.load(tile).unwrap();
    let widths: Vec<f64> = content.streets.iter().map(Street::width_m).collect();
    assert_eq!(widths, [10.0, 4.5, 4.0]);
    assert_eq!(content.streets[2].class, StreetClass::Road);
    assert_eq!(content.places[0].kind, PlaceKind::Suburb);
    sort_by_draw_order(&mut content.streets);
    let ids: Vec<i64> = content.streets.iter().map(|street| street.id).collect();
    assert_eq!(ids, [3, 174874801, 2]);
    let empty = store.load(tile.neighbor(1, 0).unwrap()).unwrap();
    assert_eq!(empty, StreetTile::default());
}

#[test]
fn reads_global_and_regional_rivers() {
    let folder = Folder::new();
    let content = deflate(RIVERS.as_bytes());
    for (name, level) in [("rivers", 3), ("regions/recife/rivers", 14)] {
        let tile = TileId::containing(level, -8.05, -34.9);
        folder.write(
            &format!("{name}/metadata.json"),
            format!(
                r#"{{"source":"s","attribution":"a","license":"l","levels":[{level}],"encoding":"zlib-json"}}"#
            )
            .as_bytes(),
        );
        folder.write(
            &format!("{name}/{level}/{}/{}.bin", tile.x, tile.y),
            &content,
        );
    }
    let store = RiverStore::open(&folder.0.join("rivers"), &folder.0.join("regions")).unwrap();
    for level in [3, 14] {
        let tile = store.load(TileId::containing(level, -8.05, -34.9)).unwrap();
        assert_eq!(tile.rivers[0].name.as_deref(), Some("Rio Capibaribe"));
        assert_eq!(tile.areas[0].rings[0].len(), 4);
    }
    let absent = store.load(TileId::containing(6, -8.05, -34.9)).unwrap();
    assert_eq!(absent, RiverTile::default());
}

#[test]
fn lanes_come_only_from_what_the_source_says() {
    let folder = Folder::new();
    let tile = write_streets(&folder, &deflate(STREETS.as_bytes()));
    let street = StreetStore::open(&folder.0)
        .unwrap()
        .load(tile)
        .unwrap()
        .streets
        .remove(0);
    assert_eq!(street.marks, StreetMarks::default());
    let counts = |oneway, marks: &str| {
        let mut street = street.clone();
        street.oneway = oneway;
        street.marks = serde_json::from_str(marks).unwrap();
        street.lane_counts()
    };
    assert_eq!(counts(true, "{}"), None);
    assert_eq!(counts(false, "{}"), None);
    assert_eq!(counts(true, r#"{"lanes":3}"#), Some((3, 0)));
    assert_eq!(counts(false, r#"{"lanes":4}"#), Some((2, 2)));
    assert_eq!(counts(false, r#"{"lanes":3}"#), None);
    assert_eq!(counts(false, r#"{"lanes":1}"#), None);
    assert_eq!(
        counts(false, r#"{"lanes":4,"lanes_backward":1}"#),
        Some((3, 1))
    );
    assert_eq!(counts(false, r#"{"lanes":2,"lanes_forward":3}"#), None);
}

#[test]
fn corrupt_tiles_are_typed_errors() {
    let folder = Folder::new();
    let tile = write_streets(&folder, &deflate(b"{\"streets\":"));
    let store = StreetStore::open(&folder.0).unwrap();
    assert!(matches!(
        store.load(tile),
        Err(DataError::InvalidContent { .. })
    ));
}

#[test]
fn duplicate_places_closer_than_two_kilometres_are_removed() {
    let two_kilometres = 2_000.0 / 111_319.49;
    let kept = remove_duplicate_places(vec![
        place(1, "Centro", PlaceKind::Neighbourhood, 0.0),
        place(2, "Centro", PlaceKind::Suburb, two_kilometres * 0.99),
        place(3, "Centro", PlaceKind::Suburb, two_kilometres * 2.0),
        place(4, "Pina", PlaceKind::Suburb, 0.0),
    ]);
    let ids: Vec<i64> = kept.iter().map(|place| place.id).collect();
    assert_eq!(ids, [2, 3, 4]);
}

#[test]
#[ignore = "precisa da pasta data, indicada em EARTH_DATA"]
fn real_tiles_have_avenida_boa_viagem_and_the_capibaribe() {
    let data = real_data();
    let streets = StreetStore::open(&data.join("regions")).unwrap();
    let tile = streets
        .load(TileId::containing(14, -8.119, -34.898))
        .unwrap();
    let avenue = tile
        .streets
        .iter()
        .find(|street| street.name.as_deref() == Some("Avenida Boa Viagem"))
        .unwrap();
    assert_eq!(avenue.class, StreetClass::Primary);
    assert_eq!(avenue.width_m(), 10.0);

    let rivers = RiverStore::open(&data.join("rivers"), &data.join("regions")).unwrap();
    let tile = rivers.load(TileId::new(14, 13161, 8906)).unwrap();
    assert!(
        tile.rivers
            .iter()
            .any(|river| river.name.as_deref() == Some("Rio Capibaribe"))
    );
    let world = rivers.load(TileId::containing(3, -3.0, -60.0)).unwrap();
    let names: Vec<_> = world
        .rivers
        .iter()
        .filter_map(|r| r.name.as_deref())
        .collect();
    assert!(
        names.iter().any(|name| name.contains("Amazonas")),
        "{names:?}"
    );
}
