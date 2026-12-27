import json
import math
import os
from pathlib import Path

DATA = Path(os.environ.get("EARTH_DATA") or Path(__file__).resolve().parents[2] / "data")
REGIONS_DIR = Path(os.environ.get("EARTH_REGIONS", DATA / "regions"))
REGIONS = {
    "recife": (-35.4, -8.6, -34.7, -7.5),
    "fernando_de_noronha": (-32.70, -4.05, -32.15, -3.65),
}
CAPITALS = json.loads((Path(__file__).resolve().parents[1] / "capitals.json").read_text())
REGIONS |= {name: tuple(capital["bounds"]) for name, capital in CAPITALS.items()}
NDVI_REGIONS = ("fernando_de_noronha",)
CROP_REGIONS = tuple(name for name, city in CAPITALS.items() if city.get("inland"))
LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL


def source_path(region: str, name: str) -> Path:
    return DATA / f"source/vegetation/{region}/{name}"


def output_path(region: str) -> Path:
    return REGIONS_DIR / region / "vegetation"


def tile_range(region: str) -> tuple[int, int, int, int]:
    west, south, east, north = REGIONS[region]
    return (
        math.floor((west + 180) / TILE_DEGREES),
        math.floor((90 - north) / TILE_DEGREES),
        math.ceil((east + 180) / TILE_DEGREES),
        math.ceil((90 - south) / TILE_DEGREES),
    )


def tile_bounds(x: int, y: int, columns: int = 1, rows: int = 1) -> tuple[float, float, float, float]:
    west, north = x * TILE_DEGREES - 180, 90 - y * TILE_DEGREES
    return west, north - rows * TILE_DEGREES, west + columns * TILE_DEGREES, north
