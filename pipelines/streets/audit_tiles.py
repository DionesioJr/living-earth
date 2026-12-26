import json
import math
import zlib
from dataclasses import dataclass
from functools import lru_cache

import numpy
from audit_paths import BUILDINGS, DATA, DETAILS, GROUND, LEVEL_12, LEVEL_14, RAILWAYS, RIVERS, STREETS, TERRAIN
from audit_paths import VEGETATION, WATER
from audit_rules import ACTIVE_RAIL, PASSAGE_HEIGHT_M, RAIL_LIFTED_M
from shapely import STRtree
from shapely.geometry import LineString, Point, Polygon
from street_index import width_of

CELLS = 256
TERRAIN_CELLS = 256
NEIGHBOUR_MARGIN_M = 60.0
MEASURED_HEIGHTS = ("measured", "tagged")


@dataclass(eq=False)
class Piece:
    id: int
    name: str
    kind: str
    line: LineString
    half: float
    bridge: bool
    tunnel: bool
    layer: int
    marks: dict

    @property
    def drivable(self) -> bool:
        return self.kind not in ("path", "cycleway", "pedestrian", "track")

    @property
    def on_the_ground(self) -> bool:
        return not self.bridge and not self.tunnel and self.layer == 0


@dataclass(eq=False)
class Building:
    id: str
    shape: Polygon
    measured: bool


def tile_of(longitude: float, latitude: float, size: float = LEVEL_14) -> tuple[int, int]:
    return math.floor((longitude + 180) / size), math.floor((90 - latitude) / size)


def read_json(folder: str, x: int, y: int) -> dict:
    path = DATA / folder / str(x) / f"{y}.bin"
    return json.loads(zlib.decompress(path.read_bytes())) if path.exists() else {}


def tiles_around(projection, bounds: tuple, margin: float):
    west, south, east, north = bounds
    first = tile_of(*projection.degrees((west - margin, north + margin)))
    last = tile_of(*projection.degrees((east + margin, south - margin)))
    for x in range(first[0], last[0] + 1):
        for y in range(first[1], last[1] + 1):
            yield x, y


def read_pieces(projection) -> list[Piece]:
    pieces = []
    for path in sorted((DATA / STREETS).glob("*/*.bin")):
        for item in json.loads(zlib.decompress(path.read_bytes()))["streets"]:
            points = [projection.metres(*point) for point in item["points"]]
            line = LineString(points)
            if len(points) < 2 or line.length < 0.05:
                continue
            pieces.append(Piece(item["id"], item.get("name") or "", item["class"], line, width_of(item) / 2,
                                item["bridge"], item["tunnel"], item["layer"], item.get("marks", {})))
    return pieces


class Network:
    def __init__(self, pieces: list[Piece]):
        self.pieces = pieces
        self.tree = STRtree([piece.line for piece in pieces])
        self.by_way: dict[int, list[Piece]] = {}
        for piece in pieces:
            self.by_way.setdefault(piece.id, []).append(piece)

    def near(self, point: tuple, reach: float):
        spot = Point(point)
        for number in self.tree.query(spot, predicate="dwithin", distance=reach):
            piece = self.pieces[number]
            yield piece, piece.line.distance(spot)

    def deepest_road(self, point: tuple) -> tuple[Piece | None, float]:
        found = [(piece.half - distance, piece.id, piece) for piece, distance in self.near(point, 25.0)
                 if piece.drivable and not piece.tunnel]
        if not found:
            return None, 0.0
        depth, _, piece = max(found, key=lambda item: item[:2])
        return piece, depth

    def nearest(self, point: tuple, reach: float) -> Piece | None:
        found = [(distance, piece.id, piece) for piece, distance in self.near(point, reach)]
        return min(found, key=lambda item: item[:2])[2] if found else None


class Store:
    def __init__(self, projection):
        self.projection = projection
        self.buildings_tile = lru_cache(maxsize=60)(self.load_buildings)
        self.details_tile = lru_cache(maxsize=64)(self.load_details)
        self.vegetation_tile = lru_cache(maxsize=64)(self.load_vegetation)
        self.rivers = self.load_rivers()
        self.rail_tile = lru_cache(maxsize=64)(self.load_rail)
        self.water_tile = lru_cache(maxsize=16)(self.load_water)
        self.terrain_tile = lru_cache(maxsize=24)(self.load_terrain)
        palms = json.loads((DATA / VEGETATION / "palms.json").read_text(encoding="utf-8"))["palms"]
        self.palms = [projection.metres(palm["longitude"], palm["latitude"]) for palm in palms]
        self.palm_tree = STRtree([Point(point) for point in self.palms])

    def shape(self, rings: list) -> Polygon:
        metres = [[self.projection.metres(*point) for point in ring] for ring in rings]
        return Polygon(metres[0], metres[1:])

    def load_buildings(self, x: int, y: int) -> tuple[list[Building], STRtree]:
        found = []
        for item in read_json(BUILDINGS, x, y).get("buildings", ()):
            if (item.get("min_height") or 0) > PASSAGE_HEIGHT_M or item.get("kind") == "roof":
                continue
            shape = self.shape(item["rings"])
            if not shape.is_valid:
                shape = shape.buffer(0)
            found.append(Building(item["id"], shape, item.get("height_source") in MEASURED_HEIGHTS))
        return found, STRtree([building.shape for building in found])

    def buildings(self, area) -> list[Building]:
        found = []
        for x, y in tiles_around(self.projection, area.bounds, NEIGHBOUR_MARGIN_M):
            buildings, tree = self.buildings_tile(x, y)
            if buildings:
                found += [buildings[number] for number in tree.query(area, predicate="intersects")]
        return found

    def load_details(self, x: int, y: int) -> dict:
        content = read_json(DETAILS, x, y)
        objects = [(item["kind"], self.projection.metres(*item["point"])) for item in content.get("objects", ())]
        objects += [("crossing", self.projection.metres(*item["point"])) for item in content.get("crossings", ())]
        tree = STRtree([Point(point) for _, point in objects])
        return {"objects": objects, "tree": tree, "paved": bool(content.get("floors"))}

    def drawn(self, area):
        for x, y in tiles_around(self.projection, area.bounds, 0):
            details = self.details_tile(x, y)
            for number in details["tree"].query(area, predicate="intersects"):
                yield details["objects"][number]

    def load_vegetation(self, x: int, y: int):
        path = DATA / VEGETATION / str(x) / f"{y}.bin"
        if not path.exists():
            return None
        return numpy.frombuffer(zlib.decompress(path.read_bytes()), numpy.uint8).reshape(3, CELLS, CELLS)

    def load_rivers(self) -> STRtree:
        return STRtree([self.shape(item["rings"]) for path in sorted((DATA / RIVERS).glob("*/*.bin"))
                        for item in read_json(RIVERS, int(path.parent.name), int(path.stem)).get("areas", ())])

    def load_rail(self, x: int, y: int) -> list[LineString]:
        lines = []
        for track in read_json(RAILWAYS, x, y).get("tracks", ()):
            if track["kind"] not in ACTIVE_RAIL:
                continue
            run = []
            for point in [*track["points"], None]:
                if point is not None and abs(point[2]) < RAIL_LIFTED_M:
                    run.append(self.projection.metres(point[0], point[1]))
                    continue
                if len(run) > 1:
                    lines.append(LineString(run))
                run = []
        return lines

    def rail(self, bounds: tuple) -> list[LineString]:
        return [line for x, y in tiles_around(self.projection, bounds, 0) for line in self.rail_tile(x, y)]

    def load_water(self, x: int, y: int):
        path = DATA / WATER / str(x) / f"{y}.bin"
        if not path.exists():
            return None
        content = zlib.decompress(path.read_bytes())
        return numpy.frombuffer(content, numpy.uint8).reshape(CELLS + 1, CELLS + 1)

    def raster_wet(self, point: tuple) -> bool:
        longitude, latitude = self.projection.degrees(point)
        x, y = tile_of(longitude, latitude, LEVEL_12)
        tile = self.water_tile(x, y)
        if tile is None:
            return False
        column = round(((longitude + 180) / LEVEL_12 - x) * CELLS)
        row = round(((90 - latitude) / LEVEL_12 - y) * CELLS)
        return int(tile[row, column]) in (1, 2, 3)

    def river_wet(self, point: tuple) -> bool:
        return len(self.rivers.query(Point(point), predicate="intersects")) > 0

    def load_terrain(self, x: int, y: int):
        for folder in (f"{GROUND}/12", TERRAIN):
            path = DATA / folder / str(x) / f"{y}.bin"
            if path.exists():
                content = zlib.decompress(path.read_bytes())
                return numpy.frombuffer(content, "<i2").reshape(TERRAIN_CELLS + 1, TERRAIN_CELLS + 1)
        return None

    def height(self, point: tuple) -> float | None:
        longitude, latitude = self.projection.degrees(point)
        x, y = tile_of(longitude, latitude, LEVEL_12)
        tile = self.terrain_tile(x, y)
        if tile is None:
            return None
        column = ((longitude + 180) / LEVEL_12 - x) * TERRAIN_CELLS
        row = ((90 - latitude) / LEVEL_12 - y) * TERRAIN_CELLS
        left, top = min(int(column), TERRAIN_CELLS - 1), min(int(row), TERRAIN_CELLS - 1)
        east, south = column - left, row - top
        window = tile[top:top + 2, left:left + 2].astype(float)
        upper = window[0, 0] * (1 - east) + window[0, 1] * east
        lower = window[1, 0] * (1 - east) + window[1, 1] * east
        return float(upper * (1 - south) + lower * south)
