import math

import numpy
import shapely
from shapely import LineString, Point
from shapely.ops import unary_union
from shapely.strtree import STRtree

from network import OPERATIONAL

MAST_SPACING_M = 45.0
MAST_REACH_M = 2.9
NEIGHBOUR_M = 7.0
PIER_SPACING_M = 20.0
PIER_LOWEST_M = 2.5
WALL_OFFSET_M = 4.8
MAPPED_WALL_REACH_M = 30.0
ILLUSTRATIVE_WALL_M = 2.5
HEIGHTS_M = {"wall": 2.5, "fence": 1.8, "retaining_wall": 2.0, "city_wall": 3.0, "guard_rail": 0.8}
SHORTEST_WALL_M = 30.0


def frame_at(line: LineString, at: float) -> tuple[numpy.ndarray, numpy.ndarray]:
    point = numpy.array(line.interpolate(at).coords[0])
    ahead = numpy.array(line.interpolate(min(at + 2, line.length)).coords[0])
    behind = numpy.array(line.interpolate(max(at - 2, 0)).coords[0])
    along = ahead - behind
    return point, along / (numpy.linalg.norm(along) or 1.0)


def bearing(direction: numpy.ndarray) -> float:
    return round(math.degrees(math.atan2(direction[0], direction[1])) % 360, 1)


def value_at(track, point, values: numpy.ndarray) -> float:
    return float(values[int(numpy.argmin(numpy.linalg.norm(track.points - point, axis=1)))])


def masts(tracks: list, index) -> list[dict]:
    drawn = [t for t in tracks if not t.tunnel and t.kind in OPERATIONAL]
    tree = STRtree([t.line for t in drawn])
    found = []
    for track in drawn:
        if track.power != "wire":
            continue
        line = track.line
        at = min(MAST_SPACING_M / 2, line.length / 2)
        while at < line.length:
            point, along = frame_at(line, at)
            at += MAST_SPACING_M
            if value_at(track, point, track.crossing):
                continue
            right = numpy.array([along[1], -along[0]])
            for side in (right, -right):
                cut = LineString([point + side * 0.8, point + side * NEIGHBOUR_M])
                if not len(tree.query(cut, predicate="intersects")):
                    foot = point + side * MAST_REACH_M
                    if any(numpy.linalg.norm(foot - other["foot"]) < 8 for other in found[-40:]):
                        break
                    found.append({
                        "foot": foot,
                        "place": index.place(foot, value_at(track, point, track.lift), track.span),
                        "heading": bearing(-side),
                        "reach": MAST_REACH_M,
                    })
                    break
    return [{k: v for k, v in mast.items() if k != "foot"} for mast in found]


def piers(tracks: list, roads, index) -> list[dict]:
    ground = STRtree([t.line for t in tracks if not t.elevated and not t.tunnel])
    found, placed = [], []
    for track in tracks:
        if not track.elevated:
            continue
        line = track.line
        height = float(track.lift.max())
        if height < PIER_LOWEST_M:
            continue
        count = max(1, round(line.length / PIER_SPACING_M))
        for step in range(count + 1):
            wanted = line.length * step / count
            for shift in (0.0, 4.0, -4.0, 8.0, -8.0):
                at = min(max(wanted + shift, 0.0), line.length)
                point, along = frame_at(line, at)
                clear = not roads.near(point, 0.8) and not len(
                    ground.query(Point(point), predicate="dwithin", distance=2.4))
                if clear and all(numpy.linalg.norm(point - other) > 3 for other in placed):
                    placed.append(point)
                    found.append({
                        "place": index.place(point, height, track.span),
                        "heading": bearing(along),
                        "width": round(track.gauge + 1.4, 2),
                    })
                    break
    return found


def portals(tracks: list, index) -> list[dict]:
    open_nodes = {t.vertices[i] for t in tracks if not t.tunnel for i in (0, -1)}
    found = []
    for track in tracks:
        if not track.tunnel or track.kind not in OPERATIONAL:
            continue
        for end, step in ((0, 1), (-1, -2)):
            if track.vertices[end] in open_nodes:
                point = track.points[end]
                inward = track.points[step] - point
                found.append({"place": index.place(point, 0.0, None), "heading": bearing(inward),
                              "width": round(track.gauge + 3.2, 2)})
    return found


def pieces_of(shape) -> list[numpy.ndarray]:
    return [numpy.array(part.coords) for part in shapely.get_parts(shape)
            if part.geom_type == "LineString" and part.length > 1]


def mapped_walls(elements: list, plane, tracks: list, platforms: list) -> list[tuple]:
    lines = [t.line for t in tracks if not t.tunnel]
    reach = unary_union([line.buffer(MAPPED_WALL_REACH_M, quad_segs=2) for line in lines])
    decks = unary_union([p.buffer(0.5) for p in platforms])
    beds = unary_union([t.line.buffer(1.6, cap_style="flat") for t in tracks if not t.tunnel and not t.elevated
                        and t.kind in OPERATIONAL])
    shapely.prepare(reach)
    walls = []
    for element in elements:
        tags = element.get("tags", {})
        kind = tags.get("barrier")
        if element["type"] != "way" or kind not in HEIGHTS_M or len(element["geometry"]) < 2:
            continue
        line = LineString(plane.metres(element["geometry"]))
        if not reach.intersects(line):
            continue
        height = tags.get("height", "").replace(",", ".").removesuffix("m").strip()
        height = float(height) if height.replace(".", "", 1).isdigit() else HEIGHTS_M[kind]
        for piece in pieces_of(line.intersection(reach).difference(decks).difference(beds)):
            walls.append(("fence" if kind in ("fence", "guard_rail") else "wall", height, False, piece))
    return walls


def illustrative_walls(tracks: list, roads, mapped: list, platforms: list) -> list[tuple]:
    metro = [t for t in tracks if t.kind == "subway" and not t.tunnel and not t.elevated]
    if not metro:
        return []
    corridor = unary_union([t.line.buffer(WALL_OFFSET_M, quad_segs=2) for t in metro])
    lines = corridor.boundary
    holes = [t.line.buffer(3.0 if not t.elevated else 8.0) for t in tracks if not t.tunnel]
    holes += [p.buffer(9.0) for p in platforms]
    holes += [LineString(piece).buffer(16.0, quad_segs=2) for _, _, _, piece in mapped]
    near = roads.crossing(corridor)
    holes += [roads.lines[i].buffer(roads.ground[i][1] + 1.0, quad_segs=2) for i in near]
    ends = [Point(t.points[i]).buffer(WALL_OFFSET_M + 1.0) for t in metro for i in (0, -1)]
    joined = [t.vertices[i] for t in tracks for i in (0, -1)]
    lonely = [ends[2 * n + k] for n, t in enumerate(metro) for k, i in enumerate((0, -1))
              if joined.count(t.vertices[i]) < 2]
    remaining = lines.difference(unary_union(holes + lonely))
    merged = shapely.line_merge(remaining) if remaining.geom_type == "MultiLineString" else remaining
    return [("wall", ILLUSTRATIVE_WALL_M, True, numpy.array(part.coords))
            for part in shapely.get_parts(merged.simplify(0.4))
            if part.geom_type == "LineString" and part.length > SHORTEST_WALL_M]
