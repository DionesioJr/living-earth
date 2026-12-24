import gzip
import re
from collections.abc import Iterator
from pathlib import Path
from xml.etree import ElementTree

from regions import SETTLEMENT_KINDS

Point = tuple[float, float]
ONEWAY_JUNCTIONS = ("roundabout", "circular")
METRES = re.compile(r"(\d+(?:[.,]\d+)?)\s*m?")


def parse_width(value: str | None) -> float | None:
    match = METRES.fullmatch(value.strip()) if value else None
    return float(match[1].replace(",", ".")) if match else None


def parse_layer(value: str | None) -> int:
    return int(value) if value and re.fullmatch(r"-?\d+", value) else 0


def is_oneway(tags: dict[str, str]) -> bool:
    if "oneway" in tags:
        return tags["oneway"] in ("yes", "true", "1", "-1")
    return tags.get("junction") in ONEWAY_JUNCTIONS or tags["highway"] == "motorway"


def to_point(element: ElementTree.Element) -> Point:
    return float(element.get("lon")), float(element.get("lat"))


def to_street(way: ElementTree.Element, tags: dict[str, str]) -> dict:
    points = [to_point(node) for node in way.iter("nd")]
    return {
        "id": int(way.get("id")),
        "name": tags.get("name"),
        "class": tags["highway"],
        "bridge": tags.get("bridge", "no") != "no",
        "tunnel": tags.get("tunnel", "no") != "no",
        "oneway": is_oneway(tags),
        "layer": parse_layer(tags.get("layer")),
        "width": parse_width(tags.get("width")),
        "points": points[::-1] if tags.get("oneway") == "-1" else points,
    }


def place_kind(tags: dict[str, str]) -> str:
    if tags.get("place") in SETTLEMENT_KINDS:
        return tags["place"]
    if tags.get("natural") in ("beach", "peak"):
        return tags["natural"]
    return "aerodrome"


def to_place(element: ElementTree.Element, tags: dict[str, str]) -> dict:
    center = element.find("center")
    return {
        "id": int(element.get("id")),
        "name": tags["name"],
        "kind": place_kind(tags),
        "point": to_point(element if center is None else center),
    }


def read_timestamp(path: Path) -> str:
    with gzip.open(path) as content:
        for _, element in ElementTree.iterparse(content):
            if element.tag == "meta":
                return element.get("osm_base")
    raise SystemExit("O arquivo do OpenStreetMap não informa a data dos dados.")


def read_features(path: Path) -> Iterator[tuple[str, dict]]:
    with gzip.open(path) as content:
        events = ElementTree.iterparse(content, events=("start", "end"))
        _, root = next(events)
        for event, element in events:
            if event == "start" or element.tag not in ("node", "way", "relation"):
                continue
            tags = {tag.get("k"): tag.get("v") for tag in element.iter("tag")}
            if element.find("nd") is not None:
                yield "streets", to_street(element, tags)
            else:
                yield "places", to_place(element, tags)
            root.clear()
