import math
import zlib
from collections import defaultdict

import numpy
import shapely
import shapely.ops
from shapely import STRtree

from ground import BARRIER_HALF_M, Frame, OpenStreetMap, corridors_of
from tiles import TILE_DEGREES, around, input_folder, read_tile

POPULAR, MIDDLE, SPARSE, CENTRE, VACANT = range(5)
EXPANSIONS_M = {POPULAR: (1.5, 4.0, 3.0), MIDDLE: (3.0, 7.0, 5.0), SPARSE: (5.0, 10.0, 6.0), CENTRE: (0.0, 5.0, 0.0)}
STREET_PULL_M = 3.0
HOUSE_KINDS = {None, "house", "residential", "detached", "semidetached_house", "terrace", "bungalow", "hut", "yes"}
TALLEST_M = 9.0
AREA_M2 = (20.0, 400.0)
SMALLEST_YARD_M2 = 6.0
TOUCH_M = 0.35
STREET_TOUCH_M = 0.7
SIMPLIFY_M = 0.45
CELL_M = 25.0
GRID_M = 0.01
NEIGHBOUR_REACH_M = 80.0
FRONT_COSINE = 0.7
VACANT_AREA_M2 = (40.0, 2_500.0)
VACANT_REACH_M = 9.0
VACANT_GRID_M = 14.0
REAL_WALL_REACH_M = 60.0
REAL_WALL_PIECE_M = 25.0
CENTRES = {
    "recife": [shapely.box(-34.8860, -8.0760, -34.8670, -8.0560)],
    "bonito": [shapely.box(-35.7325, -8.4752, -35.7260, -8.4695)],
}


class Claimed:
    def __init__(self):
        self.cells = defaultdict(list)

    def keys(self, geometry: shapely.Geometry):
        west, south, east, north = geometry.bounds
        for column in range(math.floor(west / CELL_M), math.floor(east / CELL_M) + 1):
            for row in range(math.floor(south / CELL_M), math.floor(north / CELL_M) + 1):
                yield column, row

    def near(self, geometry: shapely.Geometry) -> list[shapely.Polygon]:
        found = {id(lot): lot for key in self.keys(geometry) for lot in self.cells.get(key, ())}
        return list(found.values())

    def add(self, lot: shapely.Polygon) -> None:
        for key in self.keys(lot):
            self.cells[key].append(lot)


def polygons(geometry: shapely.Geometry) -> list[shapely.Polygon]:
    return [part for part in shapely.get_parts(geometry) if part.geom_type == "Polygon" and not part.is_empty]


def areas(geometry: shapely.Geometry) -> shapely.Geometry:
    found = polygons(geometry)
    return shapely.multipolygons(found) if found else shapely.Polygon()


def speck_ring(ring: list) -> list:
    east, north = ring[0]
    return [ring[0], [east + 1e-7, north], [east, north + 1e-7], ring[0]]


def kind_of(building: dict, area: float, is_centre: bool) -> int:
    if building.get("old_town") or is_centre:
        return CENTRE
    crowding = building.get("crowding", 0)
    if crowding >= 2 and area < 140:
        return POPULAR
    if crowding == 0:
        return SPARSE
    if area >= 110:
        return MIDDLE
    return POPULAR


def is_eligible(building: dict, area: float) -> bool:
    height = building.get("height") or building.get("estimated_height")
    return (
        building.get("front") is not None
        and "block" not in building
        and building.get("kind") in HOUSE_KINDS
        and height is not None
        and height <= TALLEST_M
        and AREA_M2[0] <= area <= AREA_M2[1]
    )


def grid_cells(piece: shapely.Polygon) -> list[shapely.Polygon]:
    west, south, east, north = piece.bounds
    columns = max(1, math.ceil((east - west) / VACANT_GRID_M))
    rows = max(1, math.ceil((north - south) / VACANT_GRID_M))
    width, height = (east - west) / columns, (north - south) / rows
    found = []
    for column in range(columns):
        for row in range(rows):
            cell = shapely.box(west + column * width, south + row * height, west + (column + 1) * width, south + (row + 1) * height)
            found.extend(
                shapely.orient_polygons(part)
                for part in polygons(shapely.intersection(piece, cell, grid_size=GRID_M))
                if part.area > SMALLEST_YARD_M2
            )
    return found


class Tile:
    def __init__(self, region: str, key: tuple[int, int], osm: OpenStreetMap):
        self.frame = Frame(key)
        self.region = region
        self.own = read_tile(input_folder(region), key, "buildings")
        self.outlines = self.outlines_of(self.own)
        reach = self.frame.scale * TILE_DEGREES / 2 + NEIGHBOUR_REACH_M
        others = [
            building
            for near in around(key)
            if near != key
            for building in read_tile(input_folder(region), near, "buildings")
        ]
        if others:
            first = self.frame.metres([building["rings"][0][0] for building in others])
            others = [others[i] for i in numpy.nonzero((numpy.abs(first) <= reach).all(axis=1))[0]]
        neighbours = self.outlines_of(others)
        self.houses = numpy.array(self.outlines + neighbours, dtype=object)
        self.house_tree = STRtree(self.houses)
        box = self.box(osm)
        corridors = corridors_of(region, key, self.frame)
        self.corridors = numpy.array(corridors, dtype=object)
        self.corridor_tree = STRtree(self.corridors)
        self.real_walls = osm.real_walls(self.frame, box)
        others = osm.obstacles(self.frame, box)
        others.extend(line.buffer(BARRIER_HALF_M, quad_segs=1) for line, _ in self.real_walls)
        self.blocked = numpy.array(corridors + others, dtype=object)
        self.blocked_tree = STRtree(self.blocked)
        self.claimed = Claimed()
        self.entries = []
        self.failed = 0
        self.centres = [self.frame.moved(area) for area in CENTRES.get(region, [])]

    def box(self, osm: OpenStreetMap) -> shapely.Geometry:
        degrees = self.frame.degrees(numpy.array([[-900.0, -900.0], [900.0, 900.0]]))
        return shapely.box(*degrees[0], *degrees[1])

    def outlines_of(self, buildings: list[dict]) -> list[shapely.Geometry]:
        rings = [building["rings"][0] for building in buildings]
        rings = [ring if len(set(map(tuple, ring))) >= 3 else speck_ring(ring) for ring in rings]
        if not rings:
            return []
        points = self.frame.metres([point for ring in rings for point in ring])
        owners = numpy.repeat(numpy.arange(len(rings)), [len(ring) for ring in rings])
        found = shapely.polygons(shapely.linearrings(points, indices=owners))
        invalid = ~shapely.is_valid(found)
        found[invalid] = shapely.buffer(found[invalid], 0)
        return list(found)

    def cut(self, shape: shapely.Geometry, skip: int | None) -> shapely.Geometry:
        taken = [self.blocked[i] for i in self.blocked_tree.query(shape, predicate="intersects")]
        taken.extend(
            self.houses[i] for i in self.house_tree.query(shape, predicate="intersects") if i != skip
        )
        taken.extend(lot for lot in self.claimed.near(shape) if lot.intersects(shape))
        if not taken:
            return shape
        west, south, east, north = shape.bounds
        taken = numpy.array(taken, dtype=object)
        try:
            taken = shapely.clip_by_rect(taken, west - 1, south - 1, east + 1, north + 1)
        except shapely.errors.GEOSException:
            pass
        taken = taken[~shapely.is_empty(taken)]
        try:
            left = shapely.difference(shape, shapely.union_all(taken))
        except shapely.errors.GEOSException:
            left = shapely.difference(shape, shapely.union_all(taken, grid_size=GRID_M), grid_size=GRID_M)
        return areas(left)

    def lot_of(self, index: int) -> None:
        building = self.own[index]
        house = self.outlines[index]
        if house.geom_type != "Polygon" or not is_eligible(building, house.area):
            return
        angle = math.radians(building["front"])
        front = numpy.array([math.sin(angle), math.cos(angle)])
        aside = numpy.array([-front[1], front[0]])
        kind = kind_of(building, house.area, any(c.intersects(house) for c in self.centres))
        side, back, ahead = EXPANSIONS_M[kind]
        ring = numpy.asarray(house.exterior.coords)
        across, along = ring @ aside, ring @ front
        low, high = across.min() - side, across.max() + side
        near, far = along.min() - back, along.max()

        def box(reach: float) -> shapely.Polygon:
            corners = [(low, near), (high, near), (high, far + reach), (low, far + reach)]
            return shapely.Polygon([aside * u + front * v for u, v in corners])

        reach = ahead + STREET_PULL_M if ahead else 0.0
        wide = box(reach)
        lot = self.cut(wide, index)
        if reach and not self.meets_street(lot, front, far):
            lot = areas(shapely.intersection(lot, box(ahead)))
        choices = polygons(shapely.union(lot, house) if not lot.is_empty else lot)
        if not choices:
            return
        lot = max(choices, key=lambda part: shapely.intersection(part, house.buffer(0.3)).area)
        lot = shapely.Polygon(lot.exterior).simplify(SIMPLIFY_M)
        if lot.geom_type != "Polygon" or lot.area - house.area < SMALLEST_YARD_M2:
            return
        lot = shapely.orient_polygons(lot)
        tags = self.edges_of(lot, index, front)
        if set(tags) != {"n"}:
            self.entries.append((index, kind, tags, numpy.asarray(lot.exterior.coords)[:-1]))
        self.claimed.add(lot)

    def meets_street(self, lot: shapely.Geometry, front: numpy.ndarray, far: float) -> bool:
        if lot.is_empty:
            return False
        points = shapely.get_coordinates(lot)
        ahead = points[points @ front > far]
        return bool(len(ahead)) and len(self.corridor_tree.query(shapely.MultiPoint(ahead), predicate="dwithin", distance=0.2)) > 0

    def edges_of(self, lot: shapely.Polygon, index: int | None, front: numpy.ndarray | None) -> str:
        points = numpy.asarray(lot.exterior.coords)
        starts, ends = points[:-1], points[1:]
        probes = [shapely.points(starts + (ends - starts) * share) for share in (0.25, 0.5, 0.75)]
        built = [self.houses[i] for i in self.house_tree.query(lot, predicate="dwithin", distance=TOUCH_M)]
        drawn = [part.exterior for part in self.claimed.near(shapely.box(*lot.bounds))]
        hiding = numpy.array(built + drawn, dtype=object)
        covered = sum(
            shapely.dwithin(hiding[:, None], probe[None, :], TOUCH_M).any(axis=0).astype(int) for probe in probes
        ) if len(hiding) else numpy.zeros(len(starts), dtype=int)
        tags = []
        for edge, (start, end) in enumerate(zip(starts, ends)):
            along = end - start
            length = float(numpy.hypot(*along))
            middle = [probe[edge] for probe in probes]
            if length < 0.4 or covered[edge] >= 2:
                tags.append("n")
                continue
            outward = numpy.array([along[1], -along[0]]) / length
            street = self.corridor_tree.query(middle[1], predicate="dwithin", distance=STREET_TOUCH_M)
            faces = front is not None and float(outward @ front) >= FRONT_COSINE
            tags.append("f" if faces and len(street) else "w")
        return "".join(tags)

    def vacant(self) -> None:
        own = [outline for outline in self.outlines if outline.geom_type == "Polygon"]
        if not own:
            return
        fabric = shapely.union_all(shapely.buffer(own, VACANT_REACH_M, quad_segs=1), grid_size=GRID_M).buffer(-VACANT_REACH_M * 0.6, quad_segs=1)
        for part in polygons(fabric):
            try:
                free = self.cut(part, None)
            except shapely.errors.GEOSException:
                self.failed += 1
                continue
            for piece in polygons(free):
                piece = piece.buffer(-0.2, join_style="mitre")
                for found in polygons(piece):
                    if VACANT_AREA_M2[0] <= found.area <= VACANT_AREA_M2[1] and not found.buffer(-2.0).is_empty:
                        self.vacant_piece(found)

    def vacant_piece(self, piece: shapely.Polygon) -> None:
        piece = shapely.orient_polygons(piece.simplify(SIMPLIFY_M * 2))
        if piece.geom_type != "Polygon" or piece.is_empty:
            return
        seed = zlib.crc32(numpy.round(numpy.asarray(piece.centroid.coords)).tobytes())
        walled = seed % 2 == 0
        self.claimed.add(piece)
        if seed % 3 == 0 and not walled:
            return
        outline = piece.exterior
        for cell in grid_cells(piece):
            index = self.nearest_house(cell.centroid)
            if index is None:
                continue
            points = numpy.asarray(cell.exterior.coords)[:-1]
            tags = "".join(
                "w" if walled and self.is_street_side(outline, (a + b) / 2) else "n"
                for a, b in zip(points, numpy.roll(points, -1, axis=0))
            )
            self.entries.append((index, VACANT, tags, points))

    def is_street_side(self, outline: shapely.LinearRing, middle: numpy.ndarray) -> bool:
        point = shapely.Point(middle)
        return outline.distance(point) < 0.05 and len(
            self.corridor_tree.query(point, predicate="dwithin", distance=STREET_TOUCH_M + 0.4)
        ) > 0

    def nearest_house(self, point: shapely.Point) -> int | None:
        found = self.house_tree.query_nearest(point, max_distance=REAL_WALL_REACH_M)
        own = [i for i in found if i < len(self.outlines)]
        return int(own[0]) if own else None

    def osm_walls(self) -> None:
        inside = shapely.box(
            *(-numpy.array([0.5, 0.5]) * self.frame.scale * TILE_DEGREES),
            *(numpy.array([0.5, 0.5]) * self.frame.scale * TILE_DEGREES),
        )
        cuts = shapely.union_all(self.corridors, grid_size=GRID_M) if len(self.corridors) else None
        for line, kind in self.real_walls:
            line = shapely.intersection(line.simplify(SIMPLIFY_M), inside)
            if cuts is not None:
                line = shapely.difference(line, cuts)
            for part in shapely.get_parts(line):
                if part.geom_type != "LineString" or part.length < 1.0:
                    continue
                count = math.ceil(part.length / REAL_WALL_PIECE_M)
                for step in range(count):
                    piece = shapely.ops.substring(part, step / count, (step + 1) / count, normalized=True)
                    index = self.nearest_house(piece.centroid)
                    if index is not None:
                        points = numpy.asarray(piece.coords)
                        self.entries.append((index, kind, "w" * (len(points) - 1), points))

    def records(self) -> list[list]:
        order = sorted(range(len(self.own)), key=lambda index: self.own[index]["id"])
        for index in order:
            try:
                self.lot_of(index)
            except shapely.errors.GEOSException:
                self.failed += 1
        self.vacant()
        self.osm_walls()
        found = []
        for index, kind, tags, points in sorted(self.entries, key=lambda entry: entry[0]):
            micro = numpy.round(self.frame.degrees(points) * 1e6).astype(numpy.int64)
            steps = numpy.vstack([micro[:1], numpy.diff(micro, axis=0)])
            found.append([index, kind, tags, steps.ravel().tolist()])
        return found
