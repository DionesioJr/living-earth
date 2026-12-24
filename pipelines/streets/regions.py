from pathlib import Path

DATA = Path(__file__).resolve().parents[2] / "data"
REGIONS = {
    "recife": (-35.4, -8.6, -34.7, -7.5),
    "fernando_de_noronha": (-32.70, -4.05, -32.15, -3.65),
}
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
    return DATA / f"source/openstreetmap/{region}.osm.xml.gz"


def output_path(region: str) -> Path:
    return DATA / f"regions/{region}/streets"
