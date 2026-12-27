import os
import sys
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1]))

from city_registry import detail_bounds_of, detailed_cities

DATA = Path(os.environ.get("EARTH_DATA") or Path(__file__).resolve().parents[2] / "data")
DETAILS = Path(os.environ.get("EARTH_CITY_DETAILS") or DATA)
REGIONS = {"recife": (-34.896, -8.085, -34.862, -8.048)}
REGIONS |= {name: tuple(city.get("centre_detail") or detail_bounds_of(name)) for name, city in detailed_cities().items()}


def detail_frame(region: str, recife_bounds: tuple) -> tuple:
    return recife_bounds if region == "recife" else REGIONS[region]


def source_folder(region: str) -> Path:
    return DETAILS / "source/city_details" / region


def output_path(region: str) -> Path:
    return DETAILS / "regions" / region / "city_details"
