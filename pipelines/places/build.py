# /// script
# requires-python = ">=3.11"
# dependencies = ["pyshp==3.2.0", "shapely==2.2.0"]
# ///
import json
import math
import shutil
import zlib
from collections import defaultdict
from collections.abc import Iterable, Iterator
from pathlib import Path

import geonames
import natural_earth
from geography import NearbyIndex, Point, label_point
from names import Labels, first_name, normalize, read_territories, shared_identifiers
from sources import CLDR_VERSION, OUTPUT

LEVELS = {0: 1, 3: 5, 5: 8, 7: None}
DECIMALS = 5
MINIMUM_FREE_BYTES = 4 * 1024**3
MAXIMUM_RANK = 12
CAPITAL_RANK = 5
REGIONAL_CAPITAL_RANK = 8
UNCERTAIN_RANK = 9
CITY_RANK_OFFSET = 2
POPULATION_RANKS = ((3_000_000, 5), (1_000_000, 6), (300_000, 7), (100_000, 8), (15_000, 9), (5_000, 10))
CITY_POPULATION = 50_000
SAME_IDENTIFIER_KM = 50
SAME_NAME_KM = 25
SAME_TOWN_KM = 10
SAME_AREA_KM = 800
CONTINENTS = {
    "AFRICA": "002",
    "NORTH AMERICA": "003",
    "SOUTH AMERICA": "005",
    "AUSTRALIA": "009",
    "ASIA": "142",
    "EUROPE": "150",
    "ANTARCTICA": "AQ",
}
WATERS = {
    "ocean": "ocean",
    "sea": "sea",
    "gulf": "gulf",
    "bay": "bay",
    "strait": "strait",
    "channel": "strait",
    "sound": "strait",
    "lagoon": "lagoon",
    "fjord": "fjord",
    "inlet": "bay",
}
COUNTRY_TYPES = {"Sovereign country", "Country", "Sovereignty", "Disputed"}
STATIONS = {"Scientific station", "Meteorological Station"}


def rank_of_zoom(zoom: float) -> int:
    return min(MAXIMUM_RANK, max(0, round(zoom) - 1))


def rank_of_population(population: int | None) -> int:
    return next((rank for minimum, rank in POPULATION_RANKS if (population or 0) >= minimum), MAXIMUM_RANK - 1)


def positive(value: float | None) -> int | None:
    return int(value) if value and value > 0 else None


def make_place(identifier, name, kind, rank, point, country=None, population=None) -> dict:
    return {
        "id": identifier,
        "name": name,
        "kind": kind,
        "rank": rank,
        "population": population,
        "country": country,
        "point": [round(point[0], DECIMALS), round(point[1], DECIMALS)],
    }


class Naming:
    def __init__(self):
        self.labels = Labels()

    def name(self, record: dict, shared: set[str]) -> str | None:
        trusted = record["wikidataid"] not in shared
        return first_name(
            *(self.labels.find(record["wikidataid"]) if trusted else ()), record["name_pt"], record["name"]
        )


def read_continents(territories: dict[str, str]) -> Iterator[dict]:
    for record, geometry in natural_earth.read_features("ne_10m_geography_regions_polys"):
        if record["featurecla"] == "Continent":
            name = territories[CONTINENTS[record["name"]]]
            yield make_place(record["ne_id"], name, "continent", 0, label_point(geometry)[0])


def country_code(record: dict) -> str | None:
    code = record["iso_a2_eh"]
    return code if len(code) == 2 and code.isalpha() else None


def names_of_area(record: dict) -> set[str]:
    return {normalize(record[key]) for key in ("name", "name_long", "name_en", "name_pt") if record.get(key)}


def read_countries(territories: dict[str, str], naming: Naming) -> tuple[list[dict], dict[str, str], set[str]]:
    records = sorted(natural_earth.read_records("ne_10m_admin_0_countries"), key=lambda record: -record["pop_est"])
    places, codes, names, used = [], {}, set(), {"AQ"}
    for record in records:
        code = country_code(record)
        if record["type"] == "Lease" or code in used or (record["type"] == "Indeterminate" and not code):
            continue
        used.update({code} - {None})
        codes[record["adm0_a3"]] = code
        name = territories.get(code) or naming.name(record, set())
        names |= names_of_area(record) | {normalize(name)}
        places.append(
            make_place(
                record["ne_id"],
                name,
                "country" if record["type"] in COUNTRY_TYPES or code in {"PS", "EH"} else "territory",
                rank_of_zoom(record["min_label"]),
                (record["label_x"], record["label_y"]),
                code,
                positive(record["pop_est"]),
            )
        )
    return places, codes, names


def read_states(codes: dict[str, str], countries: list[dict], naming: Naming) -> Iterator[dict]:
    country_names = {country["country"]: normalize(country["name"]) for country in countries}
    records = list(natural_earth.read_records("ne_10m_admin_1_states_provinces"))
    shared = shared_identifiers(records)
    for record in records:
        name, country = naming.name(record, shared), codes.get(record["adm0_a3"])
        if name and normalize(name) != country_names.get(country):
            point = record["longitude"], record["latitude"]
            yield make_place(record["ne_id"], name, "state", rank_of_zoom(record["min_label"]), point, country)


def read_areas(
    layer: str, kinds: dict[str, str], naming: Naming, country_names: set[str] = frozenset()
) -> Iterator[dict]:
    features = [
        (record, geometry)
        for record, geometry in natural_earth.read_features(layer)
        if record["featurecla"] in kinds and not names_of_area(record) & country_names
    ]
    shared = shared_identifiers(record for record, _ in features)
    measured = [(record, *label_point(geometry)) for record, geometry in features]
    for record, point, _ in sorted(measured, key=lambda item: -item[2]):
        if name := naming.name(record, shared):
            yield make_place(
                record["ne_id"], name, kinds[record["featurecla"]], rank_of_zoom(record["min_label"]), point
            )


def read_points(layer: str, kinds: dict[str, str], naming: Naming) -> Iterator[dict]:
    records = [record for record in natural_earth.read_records(layer) if record["featurecla"] in kinds]
    shared = shared_identifiers(records)
    for record in records:
        if name := naming.name(record, shared):
            point = record["long_x"], record["lat_y"]
            yield make_place(record["ne_id"], name, kinds[record["featurecla"]], rank_of_zoom(record["min_zoom"]), point)


class CityMatcher:
    def __init__(self, cities: list[dict]):
        self.by_id = {city["id"]: city for city in cities}
        self.by_wikidata = {city["wikidata"]: city for city in cities if city["wikidata"]}
        self.nearby = NearbyIndex()
        for city in cities:
            self.nearby.add(city["point"], city)

    def find(self, record: dict, point: Point) -> dict | None:
        near = {city["id"]: (distance, city) for distance, city in self.nearby.find(point, SAME_IDENTIFIER_KM)}
        for city in (self.by_id.get(record["geonamesid"]), self.by_wikidata.get(record["wikidataid"])):
            if city and city["id"] in near:
                return city
        names = {normalize(record[key]) for key in ("name", "nameascii", "name_en", "name_pt") if record[key]}
        candidates = [
            city
            for distance, city in near.values()
            if distance <= SAME_NAME_KM and names & set(map(normalize, self.names_of(city)))
        ]
        return max(candidates, key=lambda city: city["population"] or 0, default=None)

    @staticmethod
    def names_of(city: dict) -> list[str]:
        return [city["name"], city["ascii"], *city["alternates"].split(",")]


def settlement_kind(is_capital: bool, population: int | None) -> str:
    if is_capital:
        return "capital"
    return "city" if (population or 0) >= CITY_POPULATION else "town"


def read_settlements(codes: dict[str, str], naming: Naming) -> list[dict]:
    cities = list(geonames.read_cities())
    matcher = CityMatcher(cities)
    excluded = geonames.read_excluded_ids()
    records = list(natural_earth.read_records("ne_10m_populated_places"))
    shared = shared_identifiers(records)
    namesakes = {normalize(name) for city in cities for name in (city["name"], city["ascii"])}
    linked, places = {}, []
    for record in sorted(records, key=lambda record: record["scalerank"]):
        if record["featurecla"] == "Historic place" or record["geonamesid"] in excluded:
            continue
        point = record["longitude"], record["latitude"]
        is_capital = record["featurecla"] == "Admin-0 capital"
        if city := matcher.find(record, point):
            linked.setdefault(city["id"], record)
            continue
        population = positive(record["pop_max"])
        rank = min(MAXIMUM_RANK, record["scalerank"] + CITY_RANK_OFFSET)
        kind = "station" if record["featurecla"] in STATIONS else settlement_kind(is_capital, population)
        name = naming.name(record, shared)
        if normalize(name) in namesakes:
            name, population = record["name"], None
            rank = max(rank, UNCERTAIN_RANK)
            kind = "town" if kind == "city" else kind
        places.append(make_place(record["ne_id"], name, kind, rank, point, codes.get(record["adm0_a3"]), population))

    for city in cities:
        record = linked.get(city["id"])
        is_capital = city["code"] == geonames.CAPITAL_CODE
        population = city["population"] or positive(record and record["pop_max"])
        rank = rank_of_population(population)
        if record:
            rank = min(rank, record["scalerank"] + CITY_RANK_OFFSET)
        if is_capital:
            rank = min(rank, CAPITAL_RANK)
        if city["code"] == geonames.REGIONAL_CAPITAL_CODE:
            rank = min(rank, REGIONAL_CAPITAL_RANK)
        brazilian, portuguese = naming.labels.find(record["wikidataid"]) if record else (None, None)
        if record and record["wikidataid"] != city["wikidata"]:
            known = set(map(normalize, matcher.names_of(city)))
            brazilian, portuguese = (
                label if label and normalize(label) in known else None for label in (brazilian, portuguese)
            )
        name = first_name(
            city["official"], city["brazilian"], brazilian, city["portuguese"], portuguese, city["name"]
        )
        kind = settlement_kind(is_capital, population)
        places.append(make_place(city["id"], name, kind, rank, city["point"], city["country"], population))
    return places


def remove_repeated(places: Iterable[dict], limit_km: float, same_country: bool = False) -> list[dict]:
    kept, identifiers, nearby = [], set(), defaultdict(NearbyIndex)
    for place in places:
        index = nearby[normalize(place["name"]), place["country"] if same_country else None]
        if place["kind"] == "ocean":
            repeated = any(other["name"] == place["name"] for other in kept)
        else:
            repeated = any(index.find(place["point"], limit_km))
        if not repeated:
            place["id"] = -place["id"] if place["id"] in identifiers else place["id"]
            identifiers.add(place["id"])
            index.add(place["point"], place)
            kept.append(place)
    return kept


def collect_places() -> list[dict]:
    territories, naming = read_territories(), Naming()
    countries, codes, country_names = read_countries(territories, naming)
    islands = {"Island": "island", "Island group": "island", "island": "island", "island group": "island"}
    waters = read_areas("ne_10m_geography_marine_polys", WATERS, naming)
    lands = [
        *countries,
        *read_areas("ne_10m_geography_regions_polys", islands, naming, country_names),
        *read_points("ne_10m_geography_regions_points", islands, naming),
    ]
    peaks = read_points("ne_10m_geography_regions_elevation_points", {"mountain": "peak"}, naming)
    states = read_states(codes, countries, naming)
    settlements = sorted(
        read_settlements(codes, naming), key=lambda place: (place["rank"], -(place["population"] or 0), place["id"])
    )
    return [
        *read_continents(territories),
        *remove_repeated(lands, SAME_AREA_KM),
        *remove_repeated(waters, SAME_AREA_KM),
        *remove_repeated(states, SAME_NAME_KM, same_country=True),
        *remove_repeated(peaks, SAME_NAME_KM),
        *remove_repeated(settlements, SAME_TOWN_KM, same_country=True),
    ]


def level_of(rank: int) -> int:
    return next(level for level, maximum in LEVELS.items() if maximum is None or rank <= maximum)


def tile_of(point: Iterable[float], level: int) -> tuple[int, int]:
    longitude, latitude = point
    size = 180 / 2**level
    x = min(2 ** (level + 1) - 1, math.floor((longitude + 180) / size))
    return x, min(2**level - 1, math.floor((90 - latitude) / size))


def publish(places: list[dict], output: Path) -> None:
    tiles = {level: defaultdict(list) for level in LEVELS}
    for place in sorted(places, key=lambda place: (place["rank"], -(place["population"] or 0), place["id"])):
        level = level_of(place["rank"])
        tiles[level][tile_of(place["point"], level)].append(place)
    for level, contents in tiles.items():
        size = 0
        for x in {x for x, _ in contents}:
            (output / str(level) / str(x)).mkdir(parents=True, exist_ok=True)
        for (x, y), content in contents.items():
            text = json.dumps({"places": content}, ensure_ascii=False, separators=(",", ":"))
            compressed = zlib.compress(text.encode(), 9)
            (output / str(level) / str(x) / f"{y}.bin").write_bytes(compressed)
            size += len(compressed)
        for path in (output / str(level)).glob("*/*.bin"):
            if (int(path.parent.name), int(path.stem)) not in contents:
                path.unlink()
        count = sum(map(len, contents.values()))
        print(f"Nível {level}: {count} lugares em {len(contents)} blocos, {size / 1e6:.2f} MB", flush=True)


def main() -> None:
    OUTPUT.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(OUTPUT).free < MINIMUM_FREE_BYTES:
        raise SystemExit("Menos de 4 GB livres no disco. Nada foi gerado.")
    places = collect_places()
    (OUTPUT / "metadata.json").unlink(missing_ok=True)
    publish(places, OUTPUT)
    metadata = {
        "source": "GeoNames cities5000, Natural Earth 1:10m, Unicode CLDR, Wikidata",
        "attribution": "© GeoNames (CC BY 4.0). Made with Natural Earth. Nomes: Unicode CLDR e Wikidata",
        "license": "CC-BY-4.0",
        "data_timestamp": geonames.read_timestamp(),
        "encoding": "zlib-json",
        "levels": list(LEVELS),
        "level_details": {level: {"maximum_rank": maximum} for level, maximum in LEVELS.items()},
        "place_count": len(places),
        "sources": [
            {"name": "GeoNames", "license": "CC-BY-4.0", "data_timestamp": geonames.read_timestamp()},
            {"name": "Natural Earth", "license": "Public domain", "data_timestamp": natural_earth.read_timestamp()},
            {"name": "Unicode CLDR", "license": "Unicode-3.0", "version": CLDR_VERSION},
            {"name": "Wikidata", "license": "CC0-1.0"},
        ],
    }
    temporary = OUTPUT / "metadata.json.tmp"
    temporary.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    temporary.replace(OUTPUT / "metadata.json")
    print(f"{len(places)} lugares, dados de {metadata['data_timestamp']}", flush=True)


if __name__ == "__main__":
    main()
