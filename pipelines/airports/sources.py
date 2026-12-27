import csv
import gzip
import json
import os
import math
from pathlib import Path

DATA = Path(__file__).resolve().parents[2] / "data"
SOURCE = DATA / "source/airports"
REGIONS = {
    "recife": (-35.4, -8.6, -34.7, -7.5),
    "fernando_de_noronha": (-32.70, -4.05, -32.15, -3.65),
}
CAPITALS = json.loads((Path(__file__).resolve().parents[1] / "capitals.json").read_text())
REGIONS |= {name: tuple(city["bounds"]) for name, city in CAPITALS.items() if city.get("inland") or city.get("detailed")}
OVERPASS = os.environ.get("EARTH_OVERPASS", "https://overpass-api.de/api/interpreter")
RUNWAY_TABLE = "https://davidmegginson.github.io/ourairports-data/runways.csv"
METRES_PER_FOOT = 0.3048


def metres_per_degree(latitude: float) -> tuple[float, float]:
    angle = math.radians(latitude)
    longitude_metres = 111_412.84 * math.cos(angle) - 93.5 * math.cos(3 * angle)
    return longitude_metres, 111_132.92 - 559.82 * math.cos(2 * angle)


def features_path(region: str) -> Path:
    return SOURCE / f"{region}.json.gz"


def runway_table_path() -> Path:
    return SOURCE / "runways.csv"


def output_path(region: str) -> Path:
    return DATA / f"regions/{region}/airports"


def read_features(region: str) -> tuple[list[dict], str]:
    with gzip.open(features_path(region), "rt", encoding="utf-8") as content:
        answer = json.load(content)
    return answer["elements"], answer["osm3s"]["timestamp_osm_base"]


def read_runway_sizes() -> dict[tuple[str, str], tuple[float, float]]:
    with runway_table_path().open(encoding="utf-8", newline="") as content:
        return {
            (row["airport_ident"], f"{row['le_ident']}/{row['he_ident']}"): (
                float(row["length_ft"]) * METRES_PER_FOOT,
                float(row["width_ft"]) * METRES_PER_FOOT,
            )
            for row in csv.DictReader(content)
            if row["length_ft"] and row["width_ft"]
        }
