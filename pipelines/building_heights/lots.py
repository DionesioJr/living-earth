import json
import math
import zlib
from collections import defaultdict
from pathlib import Path

import numpy
import shapely
from shapely import STRtree

from calibrate import METRES_PER_DEGREE
from tiles import INPUT_REGIONS, TILE_DEGREES, input_folder, read_buildings

MARGIN_M = 120.0
STREET_REACH_M = 70.0
MAIN_REACH_M = 24.0
MAIN_CLASSES = {
    "trunk",
    "primary",
    "primary_link",
    "secondary",
    "secondary_link",
    "tertiary",
    "tertiary_link",
}
FOOT_CLASSES = {"path", "cycleway", "track"}
TALLEST_HOUSE_M = 16.0
LARGEST_HOUSE_M2 = 900.0
PROBE_M = 0.6
JOINED_SHARE = 0.5
CROWD_RADIUS_M = 40.0
CROWD_LIMITS = (4, 11, 21)
ESTATE_AREA_M2 = (90.0, 900.0)
ESTATE_LOWEST_M = 5.0
ESTATE_FEWEST = 8
ESTATE_RECTANGULAR = 0.9
OLD_TOWNS = Path(__file__).with_name("old_towns.json")


class Frame:
    def __init__(self, key: tuple[int, int]):
        self.west = (key[0] + 0.5) * TILE_DEGREES - 180
        self.south = 90 - (key[1] + 0.5) * TILE_DEGREES
        self.scale = numpy.array([METRES_PER_DEGREE * math.cos(math.radians(self.south)), METRES_PER_DEGREE])

    def metres(self, points: list) -> numpy.ndarray:
        return (numpy.asarray(points)[:, :2] - (self.west, self.south)) * self.scale


def around(key: tuple[int, int]) -> list[tuple[int, int]]:
    return [(key[0] + dx, key[1] + dy) for dx in (-1, 0, 1) for dy in (-1, 0, 1)]


def streets_near(region: str, key: tuple[int, int], frame: Frame) -> tuple[list, list[str]]:
    segments, classes = [], []
    for x, y in around(key):
        path = INPUT_REGIONS / region / "streets" / str(x) / f"{y}.bin"
        if not path.exists():
            continue
        for street in json.loads(zlib.decompress(path.read_bytes()))["streets"]:
            if street["tunnel"] or street["bridge"] or len(street["points"]) < 2:
                continue
            points = frame.metres(street["points"])
            segments.extend(numpy.stack((points[:-1], points[1:]), axis=1))
            classes.extend([street["class"]] * (len(points) - 1))
    return segments, classes


class Neighbourhood:
    def __init__(self, region: str, key: tuple[int, int]):
        self.frame = Frame(key)
        own = read_buildings(input_folder(region), key)
        self.own = own
        polygons = [self.polygon(building) for building in own]
        self.count = len(polygons)
        reach = TILE_DEGREES / 2 * self.frame.scale + MARGIN_M
        for other in around(key):
            if other == key:
                continue
            found = read_buildings(input_folder(region), other)
            if not found:
                continue
            first = self.frame.metres([building["rings"][0][0] for building in found])
            near = numpy.nonzero((numpy.abs(first) <= reach).all(axis=1))[0]
            polygons.extend(self.polygon(found[index]) for index in near)
        self.polygons = numpy.array(polygons, dtype=object)
        self.tree = STRtree(self.polygons)
        segments, classes = streets_near(region, key, self.frame)
        self.classes = numpy.array(classes, dtype=object)
        lines = shapely.linestrings(numpy.array(segments)) if segments else numpy.array([], dtype=object)
        self.streets = STRtree(lines)
        walked = numpy.array([name not in FOOT_CLASSES for name in classes], dtype=bool)
        self.roads = STRtree(lines[walked])
        self.road_classes = self.classes[walked]
        towns = json.loads(OLD_TOWNS.read_text()).get(region, [])
        self.old_towns = [shapely.Polygon(self.frame.metres(town["ring"])) for town in towns]

    def polygon(self, building: dict) -> shapely.Polygon:
        return shapely.Polygon(self.frame.metres(building["rings"][0]))

    def crowding(self) -> numpy.ndarray:
        centres = shapely.centroid(self.polygons)
        tree = STRtree(centres)
        first, _ = tree.query(centres[: self.count], predicate="dwithin", distance=CROWD_RADIUS_M)
        neighbours = numpy.bincount(first, minlength=self.count) - 1
        return numpy.searchsorted(CROWD_LIMITS, neighbours, side="right")

    def nearest_street(self, polygon: shapely.Polygon) -> tuple[numpy.ndarray, str, float] | None:
        centre = polygon.centroid
        for tree, classes in ((self.roads, self.road_classes), (self.streets, self.classes)):
            if not len(classes):
                continue
            found, distance = tree.query_nearest(
                centre, max_distance=STREET_REACH_M, return_distance=True, all_matches=False
            )
            if not found.size:
                continue
            line = tree.geometries[found[0]]
            point = line.interpolate(line.project(centre))
            toward = numpy.array([point.x - centre.x, point.y - centre.y])
            return toward, classes[found[0]], line.distance(polygon)
        return None


def rectangle_of(polygon: shapely.Polygon) -> tuple[numpy.ndarray, float, float]:
    corners = numpy.asarray(shapely.oriented_envelope(polygon).exterior.coords)
    if len(corners) < 4:
        return numpy.array([1.0, 0.0]), 0.0, 0.0
    first, second = corners[1] - corners[0], corners[2] - corners[1]
    lengths = [float(numpy.hypot(*first)), float(numpy.hypot(*second))]
    axis = first / max(lengths[0], 1e-9) if lengths[0] >= lengths[1] else second / max(lengths[1], 1e-9)
    return axis, max(lengths), min(lengths)


def front_of(axis: numpy.ndarray, toward: numpy.ndarray) -> numpy.ndarray:
    across = numpy.array([-axis[1], axis[0]])
    return max((axis, across, -axis, -across), key=lambda candidate: float(candidate @ toward))


def joined_sides(around: Neighbourhood, houses: list[tuple[int, numpy.ndarray]]) -> dict[int, int]:
    probes, owners, sides, lengths = [], [], [], []
    totals = defaultdict(float)
    for index, front in houses:
        ring = numpy.asarray(around.polygons[index].exterior.coords)
        turn = 1.0 if shapely.is_ccw(around.polygons[index].exterior) else -1.0
        aside = numpy.array([-front[1], front[0]])
        for start, end in zip(ring, ring[1:]):
            along = end - start
            length = float(numpy.hypot(*along))
            if length < 0.3:
                continue
            outward = turn * numpy.array([along[1], -along[0]]) / length
            ahead = float(outward @ front)
            side = 0 if ahead >= 0.707 else 2 if ahead <= -0.707 else 1 if outward @ aside > 0 else 3
            totals[index, side] += length
            for share in (0.25, 0.5, 0.75):
                probes.append(start + along * share + outward * PROBE_M)
                owners.append(index)
                sides.append(side)
                lengths.append(length / 3)
    joined = defaultdict(int)
    if not probes:
        return joined
    first, second = around.tree.query(shapely.points(numpy.array(probes)), predicate="intersects")
    hit = numpy.zeros(len(probes), dtype=bool)
    hit[first[second != numpy.array(owners)[first]]] = True
    covered = defaultdict(float)
    for probe in numpy.nonzero(hit)[0]:
        covered[owners[probe], sides[probe]] += lengths[probe]
    for (index, side), length in covered.items():
        if length >= JOINED_SHARE * totals[index, side]:
            joined[index] |= 1 << side
    return joined


def estates(around: Neighbourhood, key: tuple[int, int], heights: list[float | None]) -> dict[int, int]:
    groups = defaultdict(list)
    for index, height in enumerate(heights):
        polygon = around.polygons[index]
        area = polygon.area
        if height is None or height < ESTATE_LOWEST_M or height > TALLEST_HOUSE_M:
            continue
        if not ESTATE_AREA_M2[0] <= area <= ESTATE_AREA_M2[1]:
            continue
        _, long, short = rectangle_of(polygon)
        if area >= ESTATE_RECTANGULAR * long * short:
            groups[round(long), round(short)].append(index)
    found = {}
    for (long, short), members in groups.items():
        if len(members) >= ESTATE_FEWEST:
            identifier = zlib.crc32(f"{key[0]}:{key[1]}:{long}:{short}".encode())
            found.update(dict.fromkeys(members, identifier))
    return found


def describe(region: str, key: tuple[int, int], around: Neighbourhood, heights: list[float | None]) -> list[dict]:
    fields = [{} for _ in range(around.count)]
    crowding = around.crowding()
    blocks = estates(around, key, heights)
    houses = []
    for index, height in enumerate(heights):
        polygon = around.polygons[index]
        if height is None or height > TALLEST_HOUSE_M or polygon.area > LARGEST_HOUSE_M2:
            continue
        axis, _, _ = rectangle_of(polygon)
        street = around.nearest_street(polygon)
        front = front_of(axis, street[0] if street else numpy.array([0.0, -1.0]))
        houses.append((index, front))
        found = fields[index]
        found["front"] = round(math.degrees(math.atan2(front[0], front[1]))) % 360
        if street and street[1] in MAIN_CLASSES and street[2] <= MAIN_REACH_M:
            found["main_street"] = True
        if crowding[index]:
            found["crowding"] = int(crowding[index])
        if index in blocks:
            found["block"] = blocks[index]
        if any(town.contains(polygon.centroid) for town in around.old_towns):
            found["old_town"] = True
    for index, sides in joined_sides(around, houses).items():
        fields[index]["joined"] = sides
    return fields
