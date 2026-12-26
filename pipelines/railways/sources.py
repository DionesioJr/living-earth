import gzip
import json
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.append(str(ROOT / "pipelines/streets"))

from regions import REGIONS

DATA = Path(os.environ.get("EARTH_RAILWAYS") or os.environ.get("EARTH_DATA") or ROOT / "data")
TRACK_KINDS = ("rail", "subway", "light_rail", "tram", "narrow_gauge", "disused", "abandoned")

RAILS_IN_THE_PAVEMENT = {"recife": (-34.874, -8.067, -34.868, -8.058)}


def is_in_the_pavement(region: str, place: list) -> bool:
    west, south, east, north = RAILS_IN_THE_PAVEMENT.get(region, (0.0, 0.0, 0.0, 0.0))
    return west <= place[0] <= east and south <= place[1] <= north


def source_path(region: str) -> Path:
    return DATA / f"source/railways/{region}.json.gz"


def output_path(region: str) -> Path:
    return DATA / f"regions/{region}/railways"


def read_source(region: str) -> tuple[list[dict], str]:
    with gzip.open(source_path(region), "rt", encoding="utf-8") as content:
        answer = json.load(content)
    return answer["elements"], answer["osm3s"]["timestamp_osm_base"]
