import gzip
import json
from xml.etree import ElementTree

from distances import metres
from regions import BOUNDARIES, MUNICIPALITIES, settlements_path
from shapely import STRtree
from shapely.geometry import Point, shape

NEIGHBOURHOODS = {"suburb", "neighbourhood", "quarter"}
FARTHEST_NEIGHBOURHOOD_M = 2_500
COAST_DEGREES = 0.02


class Areas:
    def __init__(self, region: str):
        names = {str(item["id"]): item["nome"] for item in json.loads(MUNICIPALITIES.read_text(encoding="utf-8"))}
        features = json.loads(BOUNDARIES.read_text(encoding="utf-8"))["features"]
        self.names = [names[feature["properties"]["codarea"]] for feature in features]
        self.tree = STRtree([shape(feature["geometry"]) for feature in features])
        self.neighbourhoods = list(read_neighbourhoods(region))

    def municipality(self, point: tuple[float, float]) -> str | None:
        place = Point(point)
        found = self.tree.query(place, predicate="intersects")
        if not len(found):
            found = self.tree.query_nearest(place, max_distance=COAST_DEGREES)
        return self.names[found[0]] if len(found) else None

    def describe(self, point: tuple[float, float], municipality: str) -> str:
        near = min(self.neighbourhoods, key=lambda item: metres(point, item[1]), default=None)
        if near and metres(point, near[1]) <= FARTHEST_NEIGHBOURHOOD_M and self.municipality(near[1]) == municipality:
            return f"{near[0]}, {municipality}"
        return municipality


def read_neighbourhoods(region: str):
    with gzip.open(settlements_path(region)) as content:
        events = ElementTree.iterparse(content, events=("start", "end"))
        _, root = next(events)
        for event, element in events:
            if event == "start" or element.tag not in ("node", "way", "relation"):
                continue
            tags = {tag.get("k"): tag.get("v") for tag in element.iter("tag")}
            center = element.find("center")
            position = element if center is None else center
            if tags.get("place") in NEIGHBOURHOODS and "name" in tags and position.get("lat"):
                yield tags["name"], (float(position.get("lon")), float(position.get("lat")))
            root.clear()
