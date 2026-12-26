import json
import math
import zlib
from collections import defaultdict

from street_index import LEVEL, TILE_DEGREES

CORNER_M = 2.5
CROSSING_CLEAR_M = 2.8
DOOR_CLEAR_M = 1.5
CELL_M = 8.0
BUILDING_CELL_M = 24.0


class Buildings:
    def __init__(self, folder, projection):
        self.folder, self.projection = folder, projection
        self.loaded: set = set()
        self.cells = defaultdict(list)

    def load(self, key: tuple) -> None:
        self.loaded.add(key)
        path = self.folder / str(key[0]) / f"{key[1]}.bin"
        if not path.exists():
            return
        for building in json.loads(zlib.decompress(path.read_bytes()))["buildings"]:
            if len(building["rings"][0]) < 4 or building.get("min_height"):
                continue
            ring = [self.projection.metres(point[0], point[1]) for point in building["rings"][0]]
            xs, ys = [x for x, _ in ring], [y for _, y in ring]
            box = min(xs), min(ys), max(xs), max(ys), ring
            for column in range(math.floor(box[0] / BUILDING_CELL_M), math.floor(box[2] / BUILDING_CELL_M) + 1):
                for row in range(math.floor(box[1] / BUILDING_CELL_M), math.floor(box[3] / BUILDING_CELL_M) + 1):
                    self.cells[column, row].append(box)

    def contains(self, point: tuple) -> bool:
        longitude, latitude = self.projection.degrees(point)
        x, y = (longitude + 180) / TILE_DEGREES, (90 - latitude) / TILE_DEGREES
        for dx in (-0.03, 0.03):
            for dy in (-0.03, 0.03):
                key = math.floor(x + dx), math.floor(y + dy)
                if key not in self.loaded:
                    self.load(key)
        px, py = point
        cell = math.floor(px / BUILDING_CELL_M), math.floor(py / BUILDING_CELL_M)
        return any(west <= px <= east and south <= py <= north and is_inside(px, py, ring)
                   for west, south, east, north, ring in self.cells.get(cell, ()))


def is_inside(x: float, y: float, ring: list) -> bool:
    inside = False
    bx, by = ring[-1]
    for ax, ay in ring:
        if (ay > y) != (by > y) and x < (bx - ax) * (y - ay) / (by - ay) + ax:
            inside = not inside
        bx, by = ax, ay
    return inside


class Spots:
    def __init__(self, points):
        self.cells = defaultdict(list)
        for point in points:
            self.add(point)

    def add(self, point: tuple) -> None:
        self.cells[self.cell(point)].append(point)

    def cell(self, point: tuple) -> tuple[int, int]:
        return math.floor(point[0] / CELL_M), math.floor(point[1] / CELL_M)

    def within(self, point: tuple, reach: float) -> bool:
        column, row = self.cell(point)
        return any(math.dist(point, other) < reach for dx in (-1, 0, 1) for dy in (-1, 0, 1)
                   for other in self.cells.get((column + dx, row + dy), ()))


class Obstacles:
    def __init__(self, index, buildings: Buildings, crossings: list, doors: list):
        self.index, self.buildings = index, buildings
        self.crossings, self.doors = Spots(crossings), Spots(doors)

    def reason(self, point: tuple, chain, corner_m: float = CORNER_M) -> str | None:
        if chain is None or not chain.walkway:
            if self.index.in_carriageway(point, 0.1):
                return "carriageway"
        elif self.index.in_carriageway(point, 0.1, chain):
            return "carriageway"
        if corner_m and self.index.in_carriageway(point, corner_m, chain):
            return "corner"
        if self.crossings.within(point, CROSSING_CLEAR_M):
            return "crossing"
        if self.doors.within(point, DOOR_CLEAR_M):
            return "door"
        if self.buildings.contains(point):
            return "building"
        return None
