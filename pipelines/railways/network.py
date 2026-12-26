import heapq
import math
import re
from collections import Counter, defaultdict
from dataclasses import dataclass, field

import numpy
from shapely import LineString, Point
from shapely.ops import unary_union
from shapely.strtree import STRtree

from sources import TRACK_KINDS

STEP_M = 6.0
GRADIENT = 0.03
ROAD_CLEARANCE_M = 5.5
WATER_CLEARANCE_M = 1.2
VIADUCT_CLEARANCE_M = 4.5
VIADUCT_LENGTH_M = 150.0
CROSSING_MARGIN_M = 8.0
FOOT_HIGHWAYS = ("footway", "path", "steps", "cycleway", "pedestrian", "bridleway")
IGNORED_HIGHWAYS = ("proposed", "construction", "platform", "elevator", "corridor")
ROAD_HALF_WIDTH_M = {
    "motorway": 8.0, "trunk": 8.0, "primary": 7.0, "secondary": 6.0, "tertiary": 5.0,
    "residential": 4.0, "unclassified": 4.0, "living_street": 3.5, "service": 3.0, "track": 2.5,
}
FOOT_HALF_WIDTH_M = 1.5
OPERATIONAL = ("rail", "subway", "light_rail", "narrow_gauge", "tram")
DEFAULT_GAUGE_M = 1.435


class Plane:
    def __init__(self, bounds: tuple[float, float, float, float]):
        west, south, east, north = bounds
        latitude = math.radians((south + north) / 2)
        self.origin = numpy.array([(west + east) / 2, (south + north) / 2])
        longitude_m = 111_412.84 * math.cos(latitude) - 93.5 * math.cos(3 * latitude)
        self.scale = numpy.array([longitude_m, 111_132.92 - 559.82 * math.cos(2 * latitude)])

    def metres(self, points: list) -> numpy.ndarray:
        return (numpy.array([(p["lon"], p["lat"]) for p in points]) - self.origin) * self.scale

    def degrees(self, point) -> list[float]:
        place = numpy.asarray(point) / self.scale + self.origin
        return [round(float(place[0]), 7), round(float(place[1]), 7)]


@dataclass
class Track:
    kind: str
    tags: dict
    gauge: float
    power: str | None
    elevated: bool
    tunnel: bool
    vertices: list
    points: numpy.ndarray
    lift: numpy.ndarray = field(default=None)
    span: tuple | None = None
    crossing: numpy.ndarray = field(default=None)

    @property
    def line(self) -> LineString:
        return LineString(self.points)


def is_yes(value: str | None) -> bool:
    return value not in (None, "no")


def layer_of(tags: dict) -> int:
    value = tags.get("layer", "")
    return int(value) if re.fullmatch(r"-?\d+", value) else 0


def gauge_of(tags: dict) -> float | None:
    match = re.match(r"\d{3,4}", tags.get("gauge", ""))
    return int(match[0]) / 1000 if match else None


def power_of(tags: dict) -> str | None:
    return {"contact_line": "wire", "rail": "third", "4th_rail": "third"}.get(tags.get("electrified"))


def half_width_of(tags: dict) -> float:
    highway = tags["highway"].removesuffix("_link")
    return FOOT_HALF_WIDTH_M if highway in FOOT_HIGHWAYS else ROAD_HALF_WIDTH_M.get(highway, 4.0)


def densify(points: numpy.ndarray, nodes: list) -> tuple[list, numpy.ndarray]:
    vertices, dense = [nodes[0]], [points[0]]
    for index in range(1, len(points)):
        start, end = points[index - 1], points[index]
        pieces = max(1, math.ceil(float(numpy.linalg.norm(end - start)) / STEP_M))
        for piece in range(1, pieces + 1):
            vertices.append(nodes[index] if piece == pieces else (nodes[index - 1], nodes[index], piece))
            dense.append(start + (end - start) * piece / pieces)
    return vertices, numpy.array(dense)


def read_tracks(elements: list, plane: Plane) -> tuple[list[Track], dict]:
    ways = [e for e in elements if e["type"] == "way" and e.get("tags", {}).get("railway") in TRACK_KINDS]
    gauges = defaultdict(Counter)
    for way in ways:
        if gauge := gauge_of(way["tags"]):
            gauges[way["tags"]["railway"]][gauge] += 1
    every = sum(gauges.values(), Counter())
    fallback = every.most_common(1)[0][0] if every else DEFAULT_GAUGE_M
    assumed = Counter()
    tracks = []
    for way in ways:
        tags, kind = way["tags"], way["tags"]["railway"]
        gauge = gauge_of(tags)
        if not gauge:
            gauge = gauges[kind].most_common(1)[0][0] if gauges[kind] else fallback
            assumed[f"{kind} {gauge:.3f} m"] += 1
        tunnel = is_yes(tags.get("tunnel")) and tags["tunnel"] != "culvert"
        lifted = layer_of(tags) > 0 and not is_yes(tags.get("covered"))
        elevated = not tunnel and (is_yes(tags.get("bridge")) or lifted)
        vertices, points = densify(plane.metres(way["geometry"]), way["nodes"])
        power = power_of(tags) if kind in OPERATIONAL else None
        tracks.append(Track(kind, tags, gauge, power, elevated, tunnel, vertices, points))
    for track in tracks:
        track.lift = numpy.zeros(len(track.points))
        track.crossing = numpy.zeros(len(track.points), dtype=bool)
    return tracks, dict(assumed)


class Roads:
    def __init__(self, elements: list, plane: Plane):
        ground, water = [], []
        for element in elements:
            tags = element.get("tags", {})
            if element["type"] != "way" or len(element.get("geometry", [])) < 2:
                continue
            if "waterway" in tags and not is_yes(tags.get("tunnel")):
                water.append(LineString(plane.metres(element["geometry"])))
            elif "highway" in tags and tags["highway"] not in IGNORED_HIGHWAYS and tags.get("area") != "yes":
                grounded = not (is_yes(tags.get("bridge")) or is_yes(tags.get("tunnel")) or layer_of(tags))
                if grounded:
                    ground.append((LineString(plane.metres(element["geometry"])), half_width_of(tags), tags))
        self.ground = ground
        self.lines = [line for line, _, _ in ground]
        self.tree = STRtree(self.lines)
        self.drivable = STRtree([line for line, _, tags in ground if tags["highway"] not in FOOT_HIGHWAYS])
        self.water = STRtree(water)

    def crossing(self, geometry) -> list[int]:
        return list(self.tree.query(geometry, predicate="intersects"))

    def near(self, point, margin: float) -> bool:
        spot = Point(point)
        found = self.tree.query(spot, predicate="dwithin", distance=12.0 + margin)
        return any(self.lines[i].distance(spot) < self.ground[i][1] + margin for i in found)


def mark_crossings(tracks: list[Track], roads: Roads) -> list:
    spots = []
    for track in tracks:
        if track.elevated or track.tunnel:
            continue
        line = track.line
        for index in roads.crossing(line):
            road, half, tags = roads.ground[index]
            for spot in getattr(line.intersection(road), "geoms", [line.intersection(road)]):
                if spot.geom_type != "Point":
                    continue
                at = line.project(spot)
                direction = numpy.subtract(line.interpolate(at + 2).coords[0], line.interpolate(at - 2).coords[0])
                other = road.project(spot)
                across = numpy.subtract(road.interpolate(other + 2).coords[0], road.interpolate(other - 2).coords[0])
                sine = abs(direction[0] * across[1] - direction[1] * across[0])
                sine /= float(numpy.linalg.norm(direction) * numpy.linalg.norm(across)) or 1.0
                reach = min(half / max(sine, 0.25), 25.0) + 0.6
                distances = numpy.linalg.norm(track.points - numpy.array(spot.coords[0]), axis=1)
                track.crossing |= distances < max(reach, STEP_M / 2 + 0.1)
                spots.append((numpy.array(spot.coords[0]), tags["highway"] in FOOT_HIGHWAYS, reach))
    return spots


def components(tracks: list[Track]) -> list[list[Track]]:
    owners = defaultdict(list)
    for index, track in enumerate(tracks):
        if track.elevated:
            owners[track.vertices[0]].append(index)
            owners[track.vertices[-1]].append(index)
    parent = list(range(len(tracks)))

    def root(index: int) -> int:
        while parent[index] != index:
            parent[index] = parent[parent[index]]
            index = parent[index]
        return index

    for joined in owners.values():
        for other in joined[1:]:
            parent[root(other)] = root(joined[0])
    groups = defaultdict(list)
    for index, track in enumerate(tracks):
        if track.elevated:
            groups[root(index)].append(track)
    return list(groups.values())


def clearance_of(group: list[Track], roads: Roads, ground_tracks: STRtree) -> float:
    shape = unary_union([track.line for track in group])
    ends = unary_union([Point(track.points[i]).buffer(3.0) for track in group for i in (0, -1)])
    inner = shape.difference(ends)
    if inner.is_empty:
        return 0.0
    if len(roads.drivable.query(inner, predicate="intersects")) or len(
        ground_tracks.query(inner, predicate="intersects")
    ):
        return ROAD_CLEARANCE_M
    if len(roads.water.query(inner, predicate="intersects")):
        return WATER_CLEARANCE_M
    return VIADUCT_CLEARANCE_M if max(track.line.length for track in group) > VIADUCT_LENGTH_M else 0.0


def raise_tracks(tracks: list[Track], roads: Roads, crossings: list) -> list:
    ground_tracks = STRtree([t.line for t in tracks if not t.elevated and not t.tunnel])
    graph, places = defaultdict(list), {}
    for track in tracks:
        for index, vertex in enumerate(track.vertices):
            places[vertex] = track.points[index]
            if index:
                before = track.vertices[index - 1]
                length = float(numpy.linalg.norm(track.points[index] - track.points[index - 1]))
                if not track.elevated and not track.tunnel:
                    graph[before].append((vertex, length))
                    graph[vertex].append((before, length))
    keys = list(places)
    spot_tree = STRtree([Point(places[key]) for key in keys])
    limit = {}
    for spot, _, reach in crossings:
        for index in spot_tree.query(Point(spot), predicate="dwithin", distance=reach + 1.0):
            limit[keys[index]] = 0.0
    lifts, decks = defaultdict(float), []
    for group in components(tracks):
        height = clearance_of(group, roads, ground_tracks)
        nodes = {vertex for track in group for vertex in track.vertices}
        boundary = [vertex for vertex in nodes if vertex in graph]
        candidates = boundary or [track.vertices[i] for track in group for i in (0, -1)]
        first = max(candidates, key=lambda v: numpy.linalg.norm(places[v] - places[candidates[0]]))
        second = max(candidates, key=lambda v: numpy.linalg.norm(places[v] - places[first]))
        start, end = places[first], places[second]
        if numpy.linalg.norm(end - start) < 1.0:
            start, end = group[0].points[0], group[0].points[-1]
        for track in group:
            track.span = (tuple(start), tuple(end))
            track.lift[:] = height
        decks.append((group, height))
        if height > 0:
            run = height / GRADIENT
            seen, queue = {}, [(0.0, i, vertex) for i, vertex in enumerate(boundary)]
            heapq.heapify(queue)
            order = len(queue)
            while queue:
                distance, _, vertex = heapq.heappop(queue)
                if vertex in seen or distance > run:
                    continue
                seen[vertex] = distance
                share = 1 - distance / run
                lifts[vertex] = max(lifts[vertex], height * share * share * (3 - 2 * share))
                for other, length in graph[vertex]:
                    if other not in seen:
                        order += 1
                        heapq.heappush(queue, (distance + length, order, other))
    flat = {}
    queue = [(0.0, i, vertex) for i, vertex in enumerate(limit)]
    heapq.heapify(queue)
    order = len(queue)
    while queue:
        distance, _, vertex = heapq.heappop(queue)
        if vertex in flat or distance > ROAD_CLEARANCE_M / GRADIENT:
            continue
        flat[vertex] = max(0.0, distance - CROSSING_MARGIN_M) * GRADIENT * 1.5
        for other, length in graph[vertex]:
            if other not in flat:
                order += 1
                heapq.heappush(queue, (distance + length, order, other))
    for track in tracks:
        if track.elevated or track.tunnel:
            continue
        track.lift = numpy.array([min(lifts.get(v, 0.0), flat.get(v, math.inf)) for v in track.vertices])
    return decks
