# /// script
# requires-python = ">=3.11"
# dependencies = ["duckdb>=1.4", "shapely==2.2.0"]
# ///
import argparse
import gzip
import json
import math
import zlib
from collections import Counter, defaultdict
from datetime import date

import duckdb
from areas import Areas
from categories import is_industrial, is_station, openstreetmap_kind, overture_kind, popular_name
from distances import metres
from names import clean_name, is_same_name, normalize
from regions import REGIONS, RELEASE, openstreetmap_path, output_path, overture_path

LEAST_CONFIDENCE = 0.7
LEAST_BUSINESS_CONFIDENCE = 0.8
LEAST_CONFIRMED_CONFIDENCE = 0.4
BUSINESSES = {"restaurant", "shop", "hotel"}
SAME_PLACE_M = {
    "landmark": 350, "hospital": 400, "shopping": 350, "school": 250, "square": 350, "church": 150,
    "restaurant": 80, "shop": 80, "hotel": 150,
}
SAME_EXACT_NAME_M = {"landmark": 900, "hospital": 400, "shopping": 500, "square": 600}
CLOSED = {"closed", "permanently_closed", "temporarily_closed"}
CELL_DEGREES = 0.01


def read_openstreetmap(region: str):
    with gzip.open(openstreetmap_path(region), "rt", encoding="utf-8") as content:
        answer = json.load(content)
    for element in answer["elements"]:
        tags, position = element.get("tags", {}), element.get("center", element)
        kind = openstreetmap_kind(tags)
        official = tags.get("name", "")
        name = clean_name(popular_name(tags))
        if not kind or not name or any(key.startswith(("disused", "abandoned")) for key in tags):
            continue
        noted = 45 if "wikidata" in tags or "wikipedia" in tags else 0
        yield {
            "name": name,
            "kind": kind,
            "point": (position["lon"], position["lat"]),
            "prominence": 30 + noted + (10 if element["type"] != "node" else 0),
            "mapped": True,
            "industrial": is_industrial(tags),
            "station": is_station(tags),
            "aliases": {normalize(official)},
        }


def read_overture(region: str):
    rows = duckdb.connect().execute(
        "select name, category, confidence, operating_status, brand, has_website, x, y from read_parquet(?)",
        [overture_path(region).as_posix()],
    )
    for raw, category, confidence, status, brand, has_website, longitude, latitude in rows.fetchall():
        if not raw or not category or confidence < LEAST_CONFIRMED_CONFIDENCE or status in CLOSED:
            continue
        name = clean_name(raw)
        kind = name and overture_kind(category, name)
        if kind:
            yield {
                "name": name,
                "kind": kind,
                "point": (longitude, latitude),
                "prominence": round(confidence * 20) + (10 if brand else 0) + (5 if has_website else 0),
                "confidence": confidence,
                "mapped": False,
            }


def is_trusted_alone(item: dict) -> bool:
    least = LEAST_BUSINESS_CONFIDENCE if item["kind"] in BUSINESSES else LEAST_CONFIDENCE
    return item["confidence"] >= least


class Index:
    def __init__(self):
        self.cells = defaultdict(list)

    def add(self, item: dict) -> None:
        self.cells[cell(item["point"])].append(item)

    def twin(self, item: dict) -> dict | None:
        column, row = cell(item["point"])
        for x in range(column - 1, column + 2):
            for y in range(row - 1, row + 2):
                for other in self.cells.get((x, y), ()):
                    if is_same_place(item, other):
                        return other
        return None


def cell(point: tuple[float, float]) -> tuple[int, int]:
    return math.floor(point[0] / CELL_DEGREES), math.floor(point[1] / CELL_DEGREES)


def is_same_place(item: dict, other: dict) -> bool:
    groups = {item["kind"], other["kind"]}
    if len(groups) > 1 and not groups <= {"landmark", "square", "church", "shopping"}:
        return False
    limit = SAME_PLACE_M[other["kind"]]
    exact_limit = SAME_EXACT_NAME_M.get(other["kind"], limit)
    distance = metres(item["point"], other["point"])
    if distance > max(limit, exact_limit):
        return False
    names = {normalize(item["name"])} | item.get("aliases", set())
    other_names = {normalize(other["name"])} | other.get("aliases", set())
    if names & other_names:
        return distance <= exact_limit
    if item.get("station") or other.get("station"):
        return False
    if groups == {"landmark", "shopping"} and (item.get("industrial") or other.get("industrial")):
        return False
    return distance <= limit and is_same_name(item["name"], other["name"])


def merge(mapped: list[dict], listed: list[dict]) -> list[dict]:
    index, kept = Index(), []
    for item in sorted(mapped, key=lambda item: (-item["prominence"], len(item["name"]))):
        if not index.twin(item):
            index.add(item)
            kept.append(item)
    for item in sorted(listed, key=lambda item: (-item["confidence"], item["name"])):
        if twin := index.twin(item):
            if twin["mapped"] and not twin.get("listed"):
                twin["listed"] = True
                twin["prominence"] += item["prominence"]
        elif is_trusted_alone(item):
            index.add(item)
            kept.append(item)
    return kept


def line_of(item: dict) -> str:
    longitude, latitude = item["point"]
    fields = (item["name"], item["kind"], min(item["prominence"], 100), f"{latitude:.5f}", f"{longitude:.5f}", item["area"])
    return "\t".join(str(field).replace("\t", " ") for field in fields)


def metadata_of(region: str, items: list[dict]) -> dict:
    with gzip.open(openstreetmap_path(region), "rt", encoding="utf-8") as content:
        mapped_at = json.load(content)["osm3s"]["timestamp_osm_base"]
    licenses = duckdb.connect().execute(
        "select dataset, license, count(*) from read_parquet(?) group by all order by all",
        [overture_path(region).as_posix()],
    )
    return {
        "source": "Overture Maps Places, OpenStreetMap (Overpass API), malhas do IBGE",
        "attribution": "Lugares: Overture Maps Foundation (Meta, Microsoft: CDLA-Permissive-2.0; Foursquare: "
        "Apache-2.0; AllThePlaces: CC0). © colaboradores do OpenStreetMap (ODbL)",
        "license": "ODbL-1.0 (inclui dados CDLA-Permissive-2.0, Apache-2.0 e CC0)",
        "encoding": "zlib-tsv",
        "generated": date.today().isoformat(),
        "bounds": REGIONS[region],
        "place_count": len(items),
        "kinds": dict(Counter(item["kind"] for item in items).most_common()),
        "sources": [
            {
                "name": "Overture Places",
                "release": RELEASE,
                "datasets": [{"name": n, "license": of, "records": total} for n, of, total in licenses.fetchall()],
            },
            {"name": "OpenStreetMap", "license": "ODbL-1.0", "data_timestamp": mapped_at},
        ],
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera os lugares conhecidos de uma cidade.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    areas = Areas(region)
    merged = merge(list(read_openstreetmap(region)), list(read_overture(region)))
    items = []
    west, south, east, north = REGIONS[region]
    for item in merged:
        longitude, latitude = item["point"]
        is_inside = west <= longitude <= east and south <= latitude <= north
        if is_inside and (municipality := areas.municipality(item["point"])):
            items.append(item | {"area": areas.describe(item["point"], municipality)})
    items.sort(key=lambda item: (-item["prominence"], item["name"], item["point"]))
    folder = output_path(region)
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "metadata.json").unlink(missing_ok=True)
    text = "".join(line_of(item) + "\n" for item in items)
    (folder / "places.bin").write_bytes(zlib.compress(text.encode(), 9))
    metadata = metadata_of(region, items)
    content = json.dumps(metadata, indent=2, ensure_ascii=False) + "\n"
    (folder / "metadata.json").write_text(content, encoding="utf-8")
    print(f"{len(items)} lugares, {(folder / 'places.bin').stat().st_size / 1e6:.2f} MB")
    for kind, total in metadata["kinds"].items():
        print(f"  {kind}: {total}")


if __name__ == "__main__":
    main()
