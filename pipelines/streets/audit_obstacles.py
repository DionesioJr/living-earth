import math
import statistics

import numpy
from audit_paths import LEVEL_14
from audit_rules import BUILDING_AREA_M2, BUILDING_DEPTH_M, FACADE_FEWEST_SAMPLES, FACADE_REACH_M, FACADE_STEP_M
from audit_rules import FRONTAGE_M, GAP_MARGIN_M, HEIGHT_FEWEST_BUILDINGS, MOST_TREES_PER_CELL, OBJECT_DEPTH_M
from audit_rules import POLE_KINDS, SAMPLE_M, SIDEWALK_M, SIGN_KINDS, TREE_DEPTH_M, problem
from audit_tiles import CELLS, tile_of, tiles_around
from shapely.geometry import LineString, Point
from street_index import frame_at

JITTER_CELLS = 0.45
JITTER_STEPS = numpy.linspace(-JITTER_CELLS, JITTER_CELLS, 5)
TREE_KINDS = (1, 2)
UNKNOWN_HEIGHT = 255
UNKNOWN_TREE_HEIGHT_M = 5.0


def samples(line: LineString, step: float):
    count = max(1, math.ceil(line.length / step))
    length = line.length / count
    for number in range(count):
        yield (number + 0.5) * length, length


def located(projection, shape) -> dict:
    spot = shape.representative_point()
    longitude, latitude = projection.degrees((spot.x, spot.y))
    return {"lon": longitude, "lat": latitude}


def length_along(line: LineString, overlap) -> float:
    total = 0.0
    for part in getattr(overlap, "geoms", [overlap]):
        if part.geom_type == "Polygon" and not part.is_empty:
            places = [line.project(Point(point)) for point in part.exterior.coords]
            total += max(places) - min(places)
    return total


def intrusions(line: LineString, half: float, buildings: list) -> list[tuple[str, object, float, float]]:
    found = []
    road = line.buffer(max(half - BUILDING_DEPTH_M, 0.1), cap_style="flat")
    walk = line.buffer(half + SIDEWALK_M - BUILDING_DEPTH_M, cap_style="flat")
    for building in buildings:
        for zone, area in (("road", road), ("sidewalk", walk)):
            if not area.intersects(building.shape):
                continue
            overlap = area.intersection(building.shape)
            if overlap.area < BUILDING_AREA_M2:
                continue
            found.append((zone, building, length_along(line, overlap), overlap.area))
            break
    return found


def check_buildings(pieces: list, store) -> tuple[list, dict]:
    found, fronting = {}, {}
    for piece in pieces:
        if not piece.on_the_ground:
            continue
        nearby = store.buildings(piece.line.buffer(piece.half + FRONTAGE_M))
        fronting.update({building.id: building for building in nearby})
        if not piece.drivable:
            continue
        for zone, building, metres, area in intrusions(piece.line, piece.half, nearby):
            entry = found.setdefault(building.id, {"zone": zone, "metres": 0.0, "area": 0.0, "shape": building.shape,
                                                   "over_axis": False})
            entry["over_axis"] |= piece.line.intersects(building.shape)
            if zone == "road":
                entry["zone"] = zone
            entry["metres"] += metres
            entry["area"] += area
    problems = []
    for zone, name in (("road", "building_on_road"), ("sidewalk", "building_on_sidewalk")):
        hits = sorted((entry["area"], identity, entry) for identity, entry in found.items() if entry["zone"] == zone)
        if not hits:
            continue
        metres = sum(entry["metres"] for _, _, entry in hits)
        items = [{"id": identity, "metres": round(entry["metres"], 1), "area_m2": round(area, 1),
                  "over_axis": entry["over_axis"],
                  **located(store.projection, entry["shape"])} for area, identity, entry in reversed(hits)]
        severity = metres if name == "building_on_road" else len(hits) * 20
        problems.append(problem(name, severity, metres, len(hits), metres=metres, items=items))
    unmeasured = sum(not building.measured for building in fronting.values())
    heights = {"buildings": len(fronting), "unmeasured": unmeasured,
               "on_road": sum(entry["zone"] == "road" for entry in found.values()),
               "over_axis": sum(entry["over_axis"] for entry in found.values())}
    if len(fronting) >= HEIGHT_FEWEST_BUILDINGS:
        share = unmeasured / len(fronting)
        problems.append(problem("height_missing", share, count=unmeasured))
    return problems, heights


def facade_gap(line: LineString, store) -> float | None:
    gaps = []
    for along, _ in samples(line, FACADE_STEP_M):
        (x, y), (east, north) = frame_at(line, along)
        sides = []
        for sign in (1, -1):
            ray = LineString([(x, y), (x - north * sign * FACADE_REACH_M, y + east * sign * FACADE_REACH_M)])
            hits = [ray.intersection(building.shape).distance(Point(x, y)) for building in store.buildings(ray)]
            if hits:
                sides.append(min(hits))
        if len(sides) == 2:
            gaps.append(sum(sides))
    return statistics.median(gaps) if len(gaps) >= FACADE_FEWEST_SAMPLES else None


def check_width(pieces: list, tags_of: dict, store) -> tuple[list, dict]:
    ground = [piece for piece in pieces if piece.on_the_ground and piece.drivable]
    total = sum(piece.line.length for piece in pieces) or 1.0
    assumed = sum(piece.line.length for piece in pieces if not tags_of.get(piece.id, {}).get("width_tagged") and not piece.marks.get("width_from")) / total
    problems = [problem("width_assumed", assumed)]
    measured, narrow = [], []
    for piece in ground:
        if piece.line.length < FACADE_STEP_M * FACADE_FEWEST_SAMPLES:
            continue
        gap = facade_gap(piece.line, store)
        if gap is None:
            continue
        measured.append((gap, piece.line.length))
        if gap < piece.half * 2 + GAP_MARGIN_M:
            narrow.append((piece.line.length, gap, piece))
    length = sum(size for size, _, _ in narrow)
    if narrow:
        _, gap, piece = max(narrow, key=lambda item: item[0])
        items = [{"id": piece.id, "gap_m": round(gap, 1), "width_m": round(piece.half * 2, 1),
                  **located(store.projection, piece.line)} for _, gap, piece in narrow]
        entry = problem("width_over_facades", length / sum(size for _, size in measured), metres=length,
                        items=items)
        if entry:
            entry["text"] = (f"pista de {piece.half * 2:.1f} m não cabe entre as fachadas "
                             f"({gap:.1f} m)").replace(".", ",")
            problems.append(entry)
    facade = statistics.median(gap for gap, _ in measured) if measured else None
    return problems, {"width_assumed_share": round(assumed, 2),
                      "facade_gap_m": None if facade is None else round(facade, 1)}


def check_objects(pieces: list, way_ids: set, network, store) -> list:
    poles, signs = {}, {}
    for piece in pieces:
        if not piece.drivable or piece.tunnel or piece.bridge:
            continue
        for kind, point in store.drawn(piece.line.buffer(piece.half)):
            group = poles if kind in POLE_KINDS else signs if kind in SIGN_KINDS else None
            if group is None:
                continue
            road, depth = network.deepest_road(point)
            if road is not None and road.id in way_ids and depth > OBJECT_DEPTH_M:
                group[point] = (kind, depth)
    problems = []
    for name, group in (("pole_in_road", poles), ("sign_in_road", signs)):
        items = []
        for point, (kind, depth) in sorted(group.items(), key=lambda item: -item[1][1]):
            longitude, latitude = store.projection.degrees(point)
            items.append({"kind": kind, "depth_m": round(depth, 2), "lon": longitude, "lat": latitude})
        problems.append(problem(name, len(group), count=len(group), items=items))
    return problems


def trees_per_cell(height: int, tree_neighbours: int, cell_area: float) -> float:
    openness = 1 - tree_neighbours / 25
    tall = UNKNOWN_TREE_HEIGHT_M if height == UNKNOWN_HEIGHT else max(height, 1)
    diameter = 0.712 * tall**0.73 * (1 + 0.5 * openness) * 1.05
    return min(cell_area * 1.2 / (math.pi * (diameter / 2) ** 2), MOST_TREES_PER_CELL)


def cell_overlap(line: LineString, inner: float, corner: tuple, size: tuple) -> float:
    inside = 0
    for row in JITTER_STEPS:
        for column in JITTER_STEPS:
            point = Point(corner[0] + (0.5 + column) * size[0], corner[1] - (0.5 + row) * size[1])
            inside += line.distance(point) < inner
    return inside / len(JITTER_STEPS) ** 2


def cell_frame(store, x: int, y: int, column: int, row: int) -> tuple[tuple, tuple]:
    step = LEVEL_14 / CELLS
    west, north = x * LEVEL_14 - 180 + column * step, 90 - y * LEVEL_14 - row * step
    corner = store.projection.metres(west, north)
    opposite = store.projection.metres(west + step, north - step)
    return corner, (opposite[0] - corner[0], corner[1] - opposite[1])


def cells_near(store, line: LineString, reach: float) -> set:
    step = LEVEL_14 / CELLS
    found = set()
    for along, _ in samples(line, SAMPLE_M):
        spot = line.interpolate(along)
        for east in (-reach, 0, reach):
            for north in (-reach, 0, reach):
                longitude, latitude = store.projection.degrees((spot.x + east, spot.y + north))
                x, y = tile_of(longitude, latitude)
                column = int((longitude + 180 - x * LEVEL_14) / step)
                row = int((90 - latitude - y * LEVEL_14) / step)
                found.add((x, y, min(column, CELLS - 1), min(row, CELLS - 1)))
    return found


def check_trees(pieces: list, store) -> list:
    expected, items, seen = 0.0, [], set()
    for piece in pieces:
        if not piece.drivable or not piece.on_the_ground:
            continue
        inner = piece.half - TREE_DEPTH_M
        if all(store.details_tile(x, y)["paved"] for x, y in tiles_around(store.projection, piece.line.bounds,
                                                                       piece.half)):
            continue
        for cell in cells_near(store, piece.line, piece.half):
            x, y, column, row = cell
            if cell in seen or store.details_tile(x, y)["paved"]:
                continue
            tile = store.vegetation_tile(x, y)
            if tile is None or int(tile[0, row, column]) not in TREE_KINDS:
                continue
            corner, size = cell_frame(store, x, y, column, row)
            share = cell_overlap(piece.line, inner, corner, size)
            if not share:
                continue
            seen.add(cell)
            window = tile[0, max(row - 2, 0):row + 3, max(column - 2, 0):column + 3]
            trees = share * trees_per_cell(int(tile[1, row, column]), int(numpy.isin(window, TREE_KINDS).sum()),
                                           abs(size[0] * size[1]))
            expected += trees
            longitude, latitude = store.projection.degrees((corner[0] + size[0] / 2, corner[1] - size[1] / 2))
            items.append({"expected": round(trees, 2), "lon": longitude, "lat": latitude})
    items.sort(key=lambda item: -item["expected"])
    return [problem("tree_in_road", expected, count=len(items), items=items)]


def check_palms(pieces: list, way_ids: set, network, store) -> list:
    found = {}
    for piece in pieces:
        if not piece.drivable or not piece.on_the_ground:
            continue
        for number in store.palm_tree.query(piece.line.buffer(piece.half), predicate="intersects"):
            point = store.palms[number]
            road, depth = network.deepest_road(point)
            if road is not None and road.id in way_ids and depth > TREE_DEPTH_M:
                found[number] = point
    items = [dict(zip(("lon", "lat"), store.projection.degrees(point))) for point in found.values()]
    return [problem("palm_in_road", len(found), count=len(found), items=items)]
