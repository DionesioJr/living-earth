import gzip
import json
import re
from collections.abc import Iterator

from shapely import MultiLineString, Polygon, build_area
from shapely.geometry.base import BaseGeometry

from datasets import openstreetmap_path

RANKS = {"river": 1, "canal": 2, "stream": 3}
AREA_CLASSES = ("river", "stream", "canal", "lake", "lagoon", "pond", "reservoir")
ARTIFICIAL_WATER = ("wastewater", "basin", "pool", "salt_pool", "fountain")
COVER_TAGS = ("tunnel", "culvert", "covered")
NEGATIVE_LAYER = re.compile(r"-\d+(?:\.\d+)?")

Line = list[tuple[float, float]]


def read_response(region: str) -> dict:
    with gzip.open(openstreetmap_path(region)) as content:
        return json.load(content)


def read_timestamp(region: str) -> str:
    return read_response(region)["osm3s"]["timestamp_osm_base"]


def to_line(geometry: list[dict]) -> Line:
    return [(point["lon"], point["lat"]) for point in geometry]


def is_area(element: dict) -> bool:
    tags = element["tags"]
    if element["type"] == "relation":
        return True
    is_closed = element["geometry"][0] == element["geometry"][-1]
    return is_closed and (tags.get("waterway") not in RANKS or tags.get("natural") == "water")


def is_underground(tags: dict[str, str]) -> bool:
    return (
        any(tags.get(key, "no") != "no" for key in COVER_TAGS)
        or tags.get("location") == "underground"
        or NEGATIVE_LAYER.fullmatch(tags.get("layer", "")) is not None
    )


def area_class(tags: dict[str, str]) -> str:
    if tags.get("waterway") == "riverbank":
        return "river"
    if tags.get("water") in AREA_CLASSES:
        return tags["water"]
    return "reservoir" if tags.get("landuse") == "reservoir" else "water"


def to_properties(element: dict) -> dict:
    tags = element["tags"]
    return {"id": element["id"], "name": tags.get("name:pt") or tags.get("name")}


def member_lines(relation: dict, *roles: str) -> list[Line]:
    return [to_line(member["geometry"]) for member in relation["members"] if member["role"] in roles]


def read_open_water(region: str) -> Iterator[dict]:
    for element in read_response(region)["elements"]:
        if not is_underground(element["tags"]):
            yield element


def read_rivers(region: str) -> Iterator[tuple[dict, list[Line]]]:
    for element in read_open_water(region):
        waterway = element["tags"].get("waterway")
        if not is_area(element) and waterway in RANKS:
            properties = {"class": waterway, "rank": RANKS[waterway]}
            yield to_properties(element) | properties, [to_line(element["geometry"])]


def read_area_elements(region: str) -> Iterator[dict]:
    for element in read_open_water(region):
        if is_area(element) and element["tags"].get("water") not in ARTIFICIAL_WATER:
            yield element


def read_areas(region: str) -> Iterator[tuple[dict, BaseGeometry]]:
    for element in read_area_elements(region):
        properties = to_properties(element) | {"class": area_class(element["tags"])}
        if element["type"] == "way":
            yield properties, Polygon(to_line(element["geometry"]))
        else:
            yield properties, build_area(MultiLineString(member_lines(element, "outer", "inner", "")))
