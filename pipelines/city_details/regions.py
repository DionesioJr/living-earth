import os
from pathlib import Path

DATA = Path(os.environ.get("EARTH_DATA") or Path(__file__).resolve().parents[2] / "data")
DETAILS = Path(os.environ.get("EARTH_CITY_DETAILS") or DATA)
REGIONS = {"recife": (-34.896, -8.085, -34.862, -8.048)}


def source_folder(region: str) -> Path:
    return DETAILS / "source/city_details" / region


def output_path(region: str) -> Path:
    return DETAILS / "regions" / region / "city_details"
