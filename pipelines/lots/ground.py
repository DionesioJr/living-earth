import json
import math
import zlib

import numpy
import shapely
from shapely import STRtree

from tiles import METRES_PER_DEGREE, STREET_REGIONS, TILE_DEGREES, around, read_tile, source_path

SIDEWALK_M = 1.3
FOOTWAY_HALF_M = 0.9
FOOT_CLASSES = {"path", "cycleway", "track"}
DEFAULT_WIDTHS_M = {
    "motorway": 11.0,
    "trunk": 11.0,
    "primary": 10.0,
    "secondary": 9.0,
    "tertiary": 8.0,
    "unclassified": 7.0,
    "residential": 7.0,
    "road": 7.0,
    "busway": 7.0,
    "motorway_link": 6.0,
    "trunk_link": 6.0,
    "primary_link": 5.5,
    "secondary_link": 5.5,
    "tertiary_link": 5.5,
    "living_street": 5.0,
    "pedestrian": 5.0,
    "service": 4.5,
    "track": 3.5,
    "cycleway": 2.5,
    "path": 1.5,
}
WATERWAY_HALF_M = {"river": 8.0, "canal": 4.0, "stream": 2.0, "ditch": 1.0, "drain": 1.0}
RAIL_HALF_M = 5.0
REACH_M = 900.0
COAST_HALF_M = 12.0
BARRIER_HALF_M = 0.15
BARRIER_KINDS = {"wall": 5, "retaining_wall": 5, "city_wall": 5, "fence": 6, "hedge": 7}
AREA_KEYS = ("leisure", "place", "natural", "landuse", "amenity", "highway")


class Frame:
    def __init__(self, key: tuple[int, int]):
        self.west = (key[0] + 0.5) * TILE_DEGREES - 180
        self.south = 90 - (key[1] + 0.5) * TILE_DEGREES
        self.scale = numpy.array([METRES_PER_DEGREE * math.cos(math.radians(self.south)), METRES_PER_DEGREE])

    def metres(self, points) -> numpy.ndarray:
        return (numpy.asarray(points)[:, :2] - (self.west, self.south)) * self.scale

    def degrees(self, points: numpy.ndarray) -> numpy.ndarray:
        return points / self.scale + (self.west, self.south)

    def moved(self, geometry: shapely.Geometry) -> shapely.Geometry:
        return shapely.transform(geometry, self.metres)


def points_of(geometry: list) -> list[tuple[float, float]]:
    return [(node["lon"], node["lat"]) for node in geometry if node]


def area_of(element: dict) -> shapely.Geometry | None:
    if element["type"] == "way":
        points = points_of(element.get("geometry", []))
        if len(points) >= 4 and points[0] == points[-1]:
            return shapely.make_valid(shapely.Polygon(points))
        return None
    lines = [
        points_of(member["geometry"])
        for member in element.get("members", [])
        if member["type"] == "way" and member.get("role") != "inner" and member.get("geometry")
    ]
    lines = [shapely.LineString(line) for line in lines if len(line) >= 2]
    if not lines:
        return None
    parts = shapely.polygonize(shapely.get_parts(shapely.union_all(lines)))
    return None if parts.is_empty else parts


class OpenStreetMap:
    def __init__(self, region: str):
        self.blocked = []
        self.halves = []
        self.barriers = []
        self.barrier_kinds = []
        for element in json.loads(zlib.decompress(source_path(region).read_bytes())):
            self.add(element)
        self.blocked = numpy.array(self.blocked, dtype=object)
        self.tree = STRtree(self.blocked)
        self.barriers = numpy.array(self.barriers, dtype=object)
        self.barrier_tree = STRtree(self.barriers)

    def add(self, element: dict) -> None:
        tags = element.get("tags", {})
        line = points_of(element.get("geometry", [])) if element["type"] == "way" else []
        line = shapely.LineString(line) if len(line) >= 2 else None
        if tags.get("barrier") in BARRIER_KINDS:
            if line is not None:
                self.barriers.append(line)
                self.barrier_kinds.append(BARRIER_KINDS[tags["barrier"]])
            return
        half = WATERWAY_HALF_M.get(tags.get("waterway")) or (RAIL_HALF_M if "railway" in tags else None)
        if tags.get("natural") == "coastline":
            half = COAST_HALF_M
        if half is not None:
            if line is not None:
                self.block(line, half)
            return
        if tags.get("waterway") == "riverbank" or any(key in tags for key in AREA_KEYS):
            if (found := area_of(element)) is not None:
                self.block(found, 0.0)

    def block(self, geometry: shapely.Geometry, half: float) -> None:
        self.blocked.append(geometry)
        self.halves.append(half)

    def obstacles(self, frame: Frame, box: shapely.Geometry) -> list[shapely.Geometry]:
        found = []
        window = frame.moved(box)
        for index in self.tree.query(box):
            geometry = frame.moved(self.blocked[index])
            half = self.halves[index]
            geometry = shapely.clip_by_rect(geometry, *window.bounds) if half == 0.0 else geometry.intersection(window)
            found.extend(shapely.get_parts(geometry.buffer(half, quad_segs=2) if half else geometry))
        valid = shapely.make_valid(shapely.set_precision(numpy.array(found, dtype=object), 0.01)) if found else []
        return [part for part in shapely.get_parts(valid) if part.geom_type == "Polygon" and not part.is_empty]

    def real_walls(self, frame: Frame, box: shapely.Geometry) -> list[tuple[shapely.LineString, int]]:
        return [
            (frame.moved(self.barriers[index]), self.barrier_kinds[index])
            for index in self.barrier_tree.query(box)
        ]


def corridors_of(region: str, key: tuple[int, int], frame: Frame) -> list[shapely.Polygon]:
    pairs, halves = [], []
    for near in around(key):
        for street in read_tile(STREET_REGIONS / region / "streets", near, "streets"):
            if street["tunnel"] or len(street["points"]) < 2:
                continue
            name = street["class"]
            width = DEFAULT_WIDTHS_M.get(name, 7.0)
            if street.get("width") and street["width"] <= width * 3:
                width = street["width"]
            half = FOOTWAY_HALF_M if name in FOOT_CLASSES else width / 2 + SIDEWALK_M
            points = frame.metres(street["points"])
            pairs.extend(zip(points, points[1:]))
            halves.extend([half] * (len(points) - 1))
    if not pairs:
        return []
    lines = shapely.linestrings(numpy.array(pairs))
    window = shapely.box(-REACH_M, -REACH_M, REACH_M, REACH_M)
    near = shapely.intersects(lines, window)
    return list(shapely.buffer(lines[near], numpy.array(halves)[near], quad_segs=2))
