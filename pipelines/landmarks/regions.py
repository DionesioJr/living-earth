import os
from pathlib import Path

DATA = Path(os.environ.get("EARTH_DATA") or Path(__file__).resolve().parents[2] / "data")
LANDMARKS = Path(os.environ.get("EARTH_LANDMARKS") or DATA)
SOURCE = LANDMARKS / "source/landmarks"
MUNICIPALITIES = DATA / "source/places/search/ibge_municipalities.json"
BOUNDARIES = DATA / "source/places/search/ibge_boundaries.geojson"
RELEASE = "2026-12-16.0"
REGIONS = {
    "recife": (-35.10, -8.25, -34.80, -7.85),
}


def overture_path(region: str) -> Path:
    return SOURCE / region / "overture.parquet"


def openstreetmap_path(region: str) -> Path:
    return SOURCE / region / "openstreetmap.json.gz"


def settlements_path(region: str) -> Path:
    return DATA / f"source/openstreetmap/{region}.osm.xml.gz"


def output_path(region: str) -> Path:
    return LANDMARKS / "regions" / region / "landmarks"
