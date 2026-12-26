import json
import math
import unicodedata
import zlib
from bisect import bisect_right
from collections import defaultdict
from dataclasses import dataclass
from functools import lru_cache
from itertools import pairwise

from shapely import STRtree
from shapely.geometry import LineString, MultiLineString, Point
from shapely.ops import linemerge

DEFAULT_WIDTH_M = {
    "motorway": 11.0, "trunk": 11.0, "primary": 10.0, "secondary": 9.0, "tertiary": 8.0, "unclassified": 7.0,
    "residential": 7.0, "road": 7.0, "busway": 7.0, "motorway_link": 6.0, "trunk_link": 6.0, "primary_link": 5.5,
    "secondary_link": 5.5, "tertiary_link": 5.5, "living_street": 5.0, "pedestrian": 5.0, "service": 4.5,
    "track": 3.5, "cycleway": 2.5, "path": 1.5,
}
DRAW_ORDER = {
    "path": 0, "track": 1, "cycleway": 2, "pedestrian": 3, "service": 4, "living_street": 5, "road": 6,
    "unclassified": 6, "residential": 6, "busway": 7, "tertiary_link": 8, "tertiary": 9, "secondary_link": 10,
    "secondary": 11, "primary_link": 12, "primary": 13, "trunk_link": 14, "trunk": 15, "motorway_link": 16,
    "motorway": 17,
}
WALKWAYS = {"path", "cycleway", "pedestrian"}
NARROWEST_LANE_M = 2.7
MOST_LANES = 7
LARGEST_WIDTH_OVER_DEFAULT = 3.0
LEVEL = 14
CELL_M = 24.0
STATIONS: dict = {}
TILE_DEGREES = 180 / 2**LEVEL
NAME_PREFIXES = ("rua ", "avenida ", "av ", "r ", "travessa ", "tv ", "praca ", "estrada ", "estr ", "rodovia ",
                 "beco ", "largo ", "cais ", "ponte ", "viaduto ")


@dataclass(eq=False)
class Street:
    id: int
    name: str
    kind: str
    line: LineString
    half: float
    oneway: bool
    bridge: bool
    sidewalk: str | None
    lanes: tuple[int, int] | None
    paint_from_m: float | None

    @property
    def drivable(self) -> bool:
        return self.kind not in WALKWAYS and self.kind != "track"


@lru_cache(maxsize=None)
def plain(text: str) -> str:
    folded = unicodedata.normalize("NFKD", text or "").encode("ascii", "ignore").decode().lower()
    folded = " ".join(folded.replace(".", " ").replace("-", " ").split())
    for prefix in NAME_PREFIXES:
        if folded.startswith(prefix):
            return folded[len(prefix):]
    return folded


def lane_counts(street: dict) -> tuple[int, int] | None:
    marks = street.get("marks", {})
    total, forward, backward = (marks.get(key) for key in ("lanes", "lanes_forward", "lanes_backward"))
    if street["oneway"]:
        counts = (total, 0) if total is not None else None
    elif total is None:
        counts = (forward, backward) if forward is not None and backward is not None else None
    elif forward is not None:
        rest = backward if backward is not None else total - forward
        counts = (forward, rest) if forward + rest == total else None
    elif backward is not None:
        counts = (total - backward, backward)
    else:
        counts = (total // 2, total // 2) if total % 2 == 0 else None
    if counts is None or counts[0] <= 0 or not street["oneway"] and counts[1] <= 0 or sum(counts) > MOST_LANES:
        return None
    return counts


def width_of(street: dict) -> float:
    default = DEFAULT_WIDTH_M.get(street["class"], DEFAULT_WIDTH_M["road"])
    width = street.get("width")
    if width and 0 < width <= default * LARGEST_WIDTH_OVER_DEFAULT:
        return width
    lanes = lane_counts(street)
    return max(default, sum(lanes) * NARROWEST_LANE_M) if lanes else default


def tile_range(bounds: tuple) -> tuple[range, range]:
    west, south, east, north = bounds
    return (range(math.floor((west + 180) / TILE_DEGREES), math.floor((east + 180) / TILE_DEGREES) + 1),
            range(math.floor((90 - north) / TILE_DEGREES), math.floor((90 - south) / TILE_DEGREES) + 1))


def read_streets(folder, bounds: tuple, projection) -> list[Street]:
    xs, ys = tile_range(bounds)
    streets = []
    for x in xs:
        for y in ys:
            path = folder / str(x) / f"{y}.bin"
            if not path.exists():
                continue
            for item in json.loads(zlib.decompress(path.read_bytes()))["streets"]:
                if item.get("tunnel"):
                    continue
                points = [projection.metres(*point) for point in item["points"]]
                if len(points) < 2 or LineString(points).length < 0.05:
                    continue
                marks = item.get("marks", {})
                streets.append(Street(
                    item["id"], item.get("name") or "", item["class"], LineString(points), width_of(item) / 2,
                    item["oneway"], item["bridge"], marks.get("sidewalk"), lane_counts(item),
                    marks.get("paint_from_m")))
    return streets


@dataclass(eq=False)
class Chain:
    name: str
    line: LineString
    oneway: bool
    walkway: bool


class SegmentGrid:
    def __init__(self, streets: list[Street]):
        self.cells = defaultdict(list)
        for number, street in enumerate(streets):
            for (ax, ay), (bx, by) in pairwise(street.line.coords):
                dx, dy = bx - ax, by - ay
                squared = dx * dx + dy * dy or 1.0
                for column in range(math.floor(min(ax, bx) / CELL_M), math.floor(max(ax, bx) / CELL_M) + 1):
                    for row in range(math.floor(min(ay, by) / CELL_M), math.floor(max(ay, by) / CELL_M) + 1):
                        self.cells[column, row].append((number, ax, ay, dx, dy, squared))

    def distances(self, x: float, y: float, reach: float) -> dict[int, float]:
        found: dict[int, float] = {}
        for column in range(math.floor((x - reach) / CELL_M), math.floor((x + reach) / CELL_M) + 1):
            for row in range(math.floor((y - reach) / CELL_M), math.floor((y + reach) / CELL_M) + 1):
                for number, ax, ay, dx, dy, squared in self.cells.get((column, row), ()):
                    share = ((x - ax) * dx + (y - ay) * dy) / squared
                    share = 0.0 if share < 0 else 1.0 if share > 1 else share
                    distance = math.hypot(x - ax - dx * share, y - ay - dy * share)
                    if distance <= reach and distance < found.get(number, math.inf):
                        found[number] = distance
        return found


class StreetIndex:
    def __init__(self, streets: list[Street]):
        self.streets = streets
        self.grid = SegmentGrid(streets)
        self.chains: list[Chain] = []
        self.chain_of: dict[int, Chain] = {}
        groups = defaultdict(list)
        for street in streets:
            key = (plain(street.name), street.drivable, street.oneway) if street.name else (street.id, street.drivable)
            groups[key].append(street)
        for members in groups.values():
            self.add_chains(members)
        self.chain_tree = STRtree([chain.line for chain in self.chains])

    def add_chains(self, members: list[Street]) -> None:
        lines = MultiLineString([member.line for member in members])
        merged = linemerge(lines, directed=members[0].oneway) if len(members) > 1 else members[0].line
        parts = list(merged.geoms) if hasattr(merged, "geoms") else [merged]
        found = [Chain(members[0].name, part, members[0].oneway, not members[0].drivable) for part in parts]
        self.chains += found
        for member in members:
            middle = member.line.interpolate(0.5, normalized=True)
            self.chain_of[id(member)] = min(found, key=lambda chain: chain.line.distance(middle))

    def near(self, point: tuple, reach: float):
        for number, distance in self.grid.distances(point[0], point[1], reach).items():
            yield self.streets[number], distance

    def in_carriageway(self, point: tuple, margin: float = 0.0, skip: Chain | None = None) -> bool:
        return any(street.drivable and distance < street.half + margin
                   and (skip is None or self.chain_of[id(street)] is not skip)
                   for street, distance in self.near(point, 20.0 + margin))


def stations_of(line: LineString) -> tuple[list, list]:
    stations = STATIONS.get(line)
    if stations is None:
        points = list(line.coords)
        walked = [0.0]
        for start, end in pairwise(points):
            walked.append(walked[-1] + math.dist(start, end))
        stations = STATIONS[line] = points, walked
    return stations


def point_at(line: LineString, along: float) -> tuple[float, float]:
    points, walked = stations_of(line)
    index = min(max(bisect_right(walked, along) - 1, 0), len(points) - 2)
    (ax, ay), (bx, by) = points[index], points[index + 1]
    share = min(max((along - walked[index]) / (walked[index + 1] - walked[index] or 1.0), 0.0), 1.0)
    return ax + (bx - ax) * share, ay + (by - ay) * share


def frame_at(line: LineString, along: float) -> tuple[tuple, tuple]:
    start, end = point_at(line, along - 1.5), point_at(line, along + 1.5)
    length = math.dist(start, end) or 1.0
    return point_at(line, along), ((end[0] - start[0]) / length, (end[1] - start[1]) / length)


def beside(line: LineString, along: float, offset: float) -> tuple[float, float]:
    (x, y), (east, north) = frame_at(line, along)
    return x - north * offset, y + east * offset


def signed_offset(line: LineString, point: tuple) -> tuple[float, float]:
    along = line.project(Point(point))
    (x, y), (east, north) = frame_at(line, along)
    return along, east * (point[1] - y) - north * (point[0] - x)


def heading_to(origin: tuple, target: tuple) -> float:
    return round(math.degrees(math.atan2(target[0] - origin[0], target[1] - origin[1])) % 360, 1)
