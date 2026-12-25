import gzip
import json
from collections.abc import Iterator
from xml.etree import ElementTree

from shapely import STRtree
from shapely.geometry import Point, shape

import search_geonames
from search_records import normalize, record
from search_sources import BOUNDARIES, BRAZIL, EXTRACTS, MUNICIPALITIES

COAST_DEGREES = 0.1
SEATS = {"PPLC", "PPLA", "PPLA2"}
GONE = {"PPLH", "PPLQ", "PPLW", "PPLCH"}
FEATURES = {"BCH": "beach", "PK": "peak", "MT": "peak", "ISL": "island"}
NEIGHBOURHOODS = {"suburb", "neighbourhood", "quarter"}
LOCALITIES = {"village", "hamlet"}
SETTLEMENT_KINDS = ("neighbourhood", "locality")


class Municipalities:
    def __init__(self):
        self.names, self.states = {}, {}
        for item in json.loads(MUNICIPALITIES.read_text(encoding="utf-8")):
            code = str(item["id"])
            state = item["regiao-imediata"]["regiao-intermediaria"]["UF"]
            self.names[code] = item["nome"]
            self.states[code] = state["sigla"], state["nome"]
        features = json.loads(BOUNDARIES.read_text(encoding="utf-8"))["features"]
        self.codes = [feature["properties"]["codarea"] for feature in features]
        self.shapes = [shape(feature["geometry"]) for feature in features]
        self.tree = STRtree(self.shapes)

    def containing(self, point: tuple[float, float]) -> str | None:
        place = Point(point)
        found = self.tree.query(place, predicate="intersects")
        if not len(found):
            found = self.tree.query_nearest(place, max_distance=COAST_DEGREES)
        return self.codes[found[0]] if len(found) else None

    def record(self, code: str, name: str, kind: str, point: tuple[float, float], **extra) -> dict:
        acronym, state = self.states[code]
        where = acronym if kind == "city" else f"{self.names[code]}, {acronym}"
        return record(name, where, kind, point, country="BR", context=(state, "Brasil"), **extra)


def read_municipality_records(municipalities: Municipalities, rows: list[dict]) -> Iterator[dict]:
    seats, areas = {}, {}
    for row in rows:
        code = row["county"]
        if row["code"] == "ADM2":
            areas[code] = row
        elif row["class"] == "P" and code in municipalities.names:
            is_namesake = normalize(row["name"]) == normalize(municipalities.names[code])
            if is_namesake or row["code"] in SEATS:
                merit = (is_namesake, row["code"] in SEATS, row["population"])
                if code not in seats or merit > seats[code][0]:
                    seats[code] = merit, row
    for code, name in municipalities.names.items():
        seat = seats[code][1] if code in seats else None
        area = areas.get(code)
        source = seat or area or find_namesake(rows, code, name)
        point = source["point"]
        population = max((row["population"] for row in (source, area) if row), default=0)
        yield municipalities.record(code, name, "city", point, population=population)


def find_namesake(rows: list[dict], code: str, name: str) -> dict:
    wanted = normalize(name)
    found = [row for row in rows if row["county"][:2] == code[:2] and normalize(row["name"]) == wanted]
    if not found:
        raise SystemExit(f"Sem coordenadas para o município {name} ({code}).")
    return max(found, key=lambda row: row["population"])


def read_geonames_features(rows: list[dict]) -> Iterator[tuple[str, str, tuple[float, float], int]]:
    for row in rows:
        if row["class"] == "P" and row["code"] not in GONE:
            kind = "neighbourhood" if row["code"] == "PPLX" else "locality"
        else:
            kind = FEATURES.get(row["code"])
        if kind:
            yield row["name"], kind, row["point"], row["population"]


def extract_kind(tags: dict[str, str]) -> str | None:
    place, natural = tags.get("place"), tags.get("natural")
    if place in NEIGHBOURHOODS:
        return "neighbourhood"
    if place in LOCALITIES:
        return "locality"
    return natural if natural in ("beach", "peak") else None


def read_extract_features() -> Iterator[tuple[str, str, tuple[float, float], int]]:
    for path in sorted(EXTRACTS.glob("*.osm.xml.gz")):
        with gzip.open(path) as content:
            events = ElementTree.iterparse(content, events=("start", "end"))
            _, root = next(events)
            for event, element in events:
                if event == "start" or element.tag not in ("node", "way", "relation"):
                    continue
                tags = {tag.get("k"): tag.get("v") for tag in element.iter("tag")}
                center = element.find("center")
                position = element if center is None else center
                kind = extract_kind(tags)
                if kind and "name" in tags and element.find("nd") is None and position.get("lat"):
                    point = round(float(position.get("lon")), 5), round(float(position.get("lat")), 5)
                    population = tags.get("population", "")
                    yield tags["name"], kind, point, int(population) if population.isdigit() else 0
                root.clear()


def read_extract_date() -> str:
    dates = []
    for path in EXTRACTS.glob("*.osm.xml.gz"):
        with gzip.open(path) as content:
            dates += [next(e.get("osm_base") for _, e in ElementTree.iterparse(content) if e.tag == "meta")]
    return min(dates)[:10]


def read_brazil() -> list[dict]:
    municipalities = Municipalities()
    rows = list(search_geonames.read_rows(BRAZIL))
    cities = list(read_municipality_records(municipalities, rows))
    taken = {(normalize(city["name"]), city["point"]) for city in cities}
    features = {}
    for name, kind, point, population in (*read_extract_features(), *read_geonames_features(rows)):
        if not (code := municipalities.containing(point)):
            continue
        is_settlement = kind in SETTLEMENT_KINDS
        if is_settlement and (
            normalize(name) == normalize(municipalities.names[code]) or (normalize(name), point) in taken
        ):
            continue
        group = "settlement" if is_settlement else kind
        key = normalize(name), code, group
        if key not in features or (features[key][1] == "locality" and kind == "neighbourhood"):
            features[key] = name, kind, point, population, code
        elif population > features[key][3]:
            features[key] = (*features[key][:3], population, code)
    return cities + [
        municipalities.record(code, name, kind, point, population=population)
        for name, kind, point, population, code in features.values()
    ]
