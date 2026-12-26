import gzip
import json
import unicodedata
from collections import defaultdict
from xml.etree import ElementTree

from audit_paths import DATA, DOWNLOADS

import checklist
from areas import Areas
from crossings import is_painted
from shapely import STRtree
from shapely.geometry import LineString, Point
from street_index import plain

NOT_A_STREET = ("rio ", "riacho ", "praia ", "bacia ", "canal ", "lagoa ", "acude ", "oceano ", "cais do porto",
                "limite de municipio", "rua limite de municipio")
SIDEWALK_TAGS = ("sidewalk", "sidewalk:both", "sidewalk:left", "sidewalk:right")


def read_named_ways():
    with gzip.open(DATA / "source/openstreetmap/recife.osm.xml.gz") as content:
        events = ElementTree.iterparse(content, events=("start", "end"))
        _, root = next(events)
        for event, way in events:
            if event == "start" or way.tag != "way":
                continue
            tags = {tag.get("k"): tag.get("v") for tag in way.iter("tag")}
            points = [(float(node.get("lon")), float(node.get("lat"))) for node in way.iter("nd") if node.get("lat")]
            if tags.get("highway") in checklist.CLASSES and tags.get("name") and len(points) > 1:
                yield int(way.get("id")), tags, points
            root.clear()


def read_street_ways() -> tuple[dict, dict]:
    areas, members, tags_of = Areas("recife"), defaultdict(list), {}
    for identity, tags, points in read_named_ways():
        if min(checklist.metres(point, checklist.CENTRE) for point in points) > checklist.RADIUS_M:
            continue
        middle = points[len(points) // 2]
        municipality = areas.municipality(middle) or ""
        described = areas.describe(middle, municipality)
        neighbourhood = described.rsplit(", ", 1)[0] if ", " in described else ""
        members[tags["name"], neighbourhood, municipality].append(identity)
        tags_of[identity] = {"sidewalk_tagged": any(key in tags for key in SIDEWALK_TAGS),
                             "width_tagged": "width" in tags,
                             "length_m": sum(checklist.metres(a, b) for a, b in zip(points, points[1:]))}
    return members, tags_of


def point_kinds(tags: dict) -> list[str]:
    highway = tags.get("highway")
    if highway == "crossing":
        return ["crossing"] if is_painted(tags) else []
    if highway == "traffic_signals":
        return ["signal"]
    if highway in ("stop", "give_way") or "traffic_sign" in tags:
        return ["sign"]
    if highway == "bus_stop":
        return ["bus_stop"]
    if highway == "street_lamp":
        return ["light"]
    if tags.get("amenity") in ("waste_basket", "waste_disposal"):
        return ["waste_bin"]
    return ["level_crossing"] if tags.get("railway") == "level_crossing" else []


class Points:
    def __init__(self, entries: list[tuple[str, int, tuple]]):
        self.entries = entries
        self.tree = STRtree([Point(point) for _, _, point in entries]) if entries else None

    def near(self, area, kind: str | None = None):
        if self.tree is None:
            return
        for number in self.tree.query(area, predicate="intersects"):
            entry = self.entries[number]
            if kind is None or entry[0] == kind:
                yield entry


class Lines:
    def __init__(self, entries: list[tuple[LineString, dict]]):
        self.entries = entries
        self.tree = STRtree([line for line, _ in entries]) if entries else None

    def near(self, point: tuple, reach: float):
        if self.tree is None:
            return
        spot = Point(point)
        for number in self.tree.query(spot, predicate="dwithin", distance=reach):
            line, info = self.entries[number]
            yield line, info, line.distance(spot)


def read_osm_points(projection) -> tuple[Points, Lines]:
    elements = json.loads((DOWNLOADS / "osm_points.json").read_text(encoding="utf-8"))["elements"]
    points, sidewalks = [], []
    for element in elements:
        tags = element.get("tags", {})
        if element["type"] == "node":
            place = projection.metres(element["lon"], element["lat"])
            points += [(kind, element["id"], place) for kind in point_kinds(tags)]
        elif tags.get("footway") == "sidewalk" and len(element.get("geometry", ())) > 1:
            sidewalks.append((LineString(projection.path(element["geometry"])), {"id": element["id"]}))
    return Points(points), Lines(sidewalks)


def is_street(name: str) -> bool:
    folded = unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode().lower()
    return not folded.startswith(NOT_A_STREET)


def read_city_segments(projection) -> Lines:
    content = json.loads((DOWNLOADS / "city_segments.geojson").read_text(encoding="utf-8"))
    segments = []
    for feature in content["features"]:
        geometry, properties = feature["geometry"], feature["properties"]
        name = properties.get("NLGPAVOFIC") or properties.get("NLOGRACONC") or ""
        if not geometry or not is_street(name):
            continue
        parts = geometry["coordinates"] if geometry["type"] == "MultiLineString" else [geometry["coordinates"]]
        info = {"name": name, "key": plain(name), "paved": properties.get("FLGPAVINDP") or "X",
                "id": int(properties.get("OBJECTID") or 0)}
        for part in parts:
            if len(part) > 1:
                segments.append((LineString([projection.metres(*point[:2]) for point in part]), info))
    return Lines(segments)
