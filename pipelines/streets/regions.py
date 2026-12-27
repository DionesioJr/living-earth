import json
import os
from pathlib import Path

DATA = Path(__file__).resolve().parents[2] / "data"
SOURCE = Path(os.environ.get("EARTH_STREET_SOURCE", DATA / "source/openstreetmap"))
REGIONS_DIR = Path(os.environ.get("EARTH_REGIONS", DATA / "regions"))
REGIONS = {
    "recife": (-35.4, -8.6, -34.7, -7.5),
    "fernando_de_noronha": (-32.70, -4.05, -32.15, -3.65),
}
CAPITALS = json.loads((Path(__file__).resolve().parents[1] / "capitals.json").read_text())
REGIONS |= {name: tuple(capital["bounds"]) for name, capital in CAPITALS.items()}
INLAND = frozenset(name for name, capital in CAPITALS.items() if capital.get("inland"))
STREET_CLASSES = (
    "motorway",
    "motorway_link",
    "trunk",
    "trunk_link",
    "primary",
    "primary_link",
    "secondary",
    "secondary_link",
    "tertiary",
    "tertiary_link",
    "unclassified",
    "residential",
    "living_street",
    "service",
    "busway",
    "road",
    "pedestrian",
    "track",
    "path",
    "cycleway",
)
SETTLEMENT_KINDS = ("city", "town", "village", "hamlet", "suburb", "quarter", "neighbourhood")


def source_path(region: str) -> Path:
    return SOURCE / f"{region}.osm.xml.gz"


def output_path(region: str) -> Path:
    return REGIONS_DIR / region / "streets"
