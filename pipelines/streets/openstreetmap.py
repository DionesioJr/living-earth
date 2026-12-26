import gzip
import re
from collections.abc import Iterator
from pathlib import Path
from xml.etree import ElementTree

from geography import Point
from regions import SETTLEMENT_KINDS

ONEWAY_JUNCTIONS = ("roundabout", "circular")
METRES = re.compile(r"(\d+(?:[.,]\d+)?)\s*m?")
PAINTED_CLASSES = (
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
    "busway",
    "road",
)
UNPAINTABLE_SURFACES = (
    "unpaved",
    "compacted",
    "dirt",
    "earth",
    "ground",
    "mud",
    "sand",
    "grass",
    "gravel",
    "fine_gravel",
    "pebblestone",
    "sett",
    "cobblestone",
    "unhewn_cobblestone",
    "paving_stones",
    "wood",
)
CYCLE_KINDS = {
    "lane": "lane",
    "track": "track",
    "opposite_lane": "lane",
    "opposite_track": "track",
}
TEXT_KEYS = ("surface", "smoothness")
LANE_KEYS = {"lanes": "lanes", "lanes:forward": "lanes_forward", "lanes:backward": "lanes_backward"}


def parse_width(value: str | None) -> float | None:
    match = METRES.fullmatch(value.strip()) if value else None
    return float(match[1].replace(",", ".")) if match else None


def parse_layer(value: str | None) -> int:
    return int(value) if value and re.fullmatch(r"-?\d+", value) else 0


def is_oneway(tags: dict[str, str]) -> bool:
    if "oneway" in tags:
        return tags["oneway"] in ("yes", "true", "1", "-1")
    return tags.get("junction") in ONEWAY_JUNCTIONS or tags["highway"] == "motorway"


def parse_sidewalk(tags: dict[str, str]) -> str | None:
    value = tags.get("sidewalk")
    left = value in ("both", "left") or "yes" in (tags.get("sidewalk:both"), tags.get("sidewalk:left"))
    right = value in ("both", "right") or "yes" in (tags.get("sidewalk:both"), tags.get("sidewalk:right"))
    if left and right:
        return "both"
    return "left" if left else "right" if right else None


def parse_cycle_lanes(tags: dict[str, str]) -> dict[str, str]:
    general = tags.get("cycleway", "")
    sides = {}
    if general in CYCLE_KINDS:
        if general.startswith("opposite"):
            sides["left"] = CYCLE_KINDS[general]
        elif is_oneway(tags):
            sides["right"] = CYCLE_KINDS[general]
        else:
            sides = dict.fromkeys(("left", "right"), CYCLE_KINDS[general])
    if tags.get("cycleway:both") in CYCLE_KINDS:
        sides = dict.fromkeys(("left", "right"), CYCLE_KINDS[tags["cycleway:both"]])
    for side in ("left", "right"):
        value = tags.get(f"cycleway:{side}")
        if value in CYCLE_KINDS:
            sides[side] = CYCLE_KINDS[value]
        elif value is not None:
            sides.pop(side, None)
    if tags.get("oneway") == "-1":
        sides = {{"left": "right", "right": "left"}[side]: kind for side, kind in sides.items()}
    return {f"cycle_{side}": kind for side, kind in sides.items()}


def is_paintable(tags: dict[str, str]) -> bool:
    return (
        tags["highway"] in PAINTED_CLASSES
        and tags.get("tunnel", "no") == "no"
        and tags.get("surface") not in UNPAINTABLE_SURFACES
        and tags.get("lane_markings") != "no"
        and tags.get("oneway") not in ("reversible", "alternating")
    )


def to_marks(tags: dict[str, str]) -> dict:
    marks = {}
    for key, name in LANE_KEYS.items():
        value = tags.get(key, "")
        if re.fullmatch(r"[1-9]", value):
            marks[name] = int(value)
    if "turn:lanes" in tags:
        marks["turn_lanes"] = tags["turn:lanes"]
    marks |= {key: tags[key] for key in TEXT_KEYS if key in tags}
    marks |= parse_cycle_lanes(tags)
    sidewalk = parse_sidewalk(tags)
    if sidewalk:
        marks["sidewalk"] = sidewalk
    if tags.get("oneway") == "-1":
        marks.pop("turn_lanes", None)
        if sidewalk in ("left", "right"):
            marks["sidewalk"] = "left" if sidewalk == "right" else "right"
    if is_paintable(tags):
        marks["paint_from_m"] = 0.0
    return marks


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
        "marks": to_marks(tags),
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
