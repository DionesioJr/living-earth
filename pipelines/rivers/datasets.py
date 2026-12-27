import json
import os
from pathlib import Path

DATA = Path(os.environ.get("EARTH_DATA") or Path(__file__).resolve().parents[2] / "data")
OUTPUT_ROOT = Path(os.environ.get("EARTH_WORLD_OUTPUT") or DATA)
SOURCE = DATA / "source/rivers"
WORLD = "world"
WORLD_BOUNDS = (-180.0, -90.0, 180.0, 90.0)
REGIONS_DIR = Path(os.environ.get("EARTH_REGIONS", DATA / "regions"))
REGIONS = {
    "recife": (-35.4, -8.6, -34.7, -7.5),
    "fernando_de_noronha": (-32.70, -4.05, -32.15, -3.65),
}
CAPITALS = json.loads((Path(__file__).resolve().parents[1] / "capitals.json").read_text())
REGIONS |= {name: tuple(capital["bounds"]) for name, capital in CAPITALS.items()}
DATASETS = (WORLD, *REGIONS)
REGION_LEVEL = 14
REGION_DECIMALS = 7
WORLD_DECIMALS = 5
WORLD_LEVELS = {
    3: {"maximum_rank": 6, "simplification_degrees": 0.02},
    6: {"maximum_rank": None, "simplification_degrees": 0.0},
}
NATURAL_EARTH_RIVERS = (
    "ne_10m_rivers_lake_centerlines",
    "ne_10m_rivers_australia",
    "ne_10m_rivers_europe",
    "ne_10m_rivers_north_america",
)
NATURAL_EARTH_LAKES = (
    "ne_10m_lakes",
    "ne_10m_lakes_australia",
    "ne_10m_lakes_europe",
    "ne_10m_lakes_north_america",
)


def natural_earth_path(layer: str) -> Path:
    return SOURCE / f"natural_earth/{layer}.zip"


def openstreetmap_path(region: str) -> Path:
    return SOURCE / f"openstreetmap/{region}.json.gz"


def output_path(dataset: str) -> Path:
    return OUTPUT_ROOT / "rivers" if dataset == WORLD else REGIONS_DIR / dataset / "rivers"
