import math

from geometry import lines_of
from shapely.geometry import LineString
from shapely.ops import linemerge, unary_union

TOUCHING_M = 6.0
SHORTEST_M = 4.0
SIMPLIFY_M = 0.8
STAIRS_REACH_M = 6.0


def build_quays(land, water, paved, frame) -> list:
    built = unary_union([land, paved])
    edge = water.boundary.intersection(built.buffer(TOUCHING_M)).intersection(frame.buffer(-TOUCHING_M))
    merged = linemerge(list(lines_of(edge))) if not edge.is_empty else edge
    return [line.simplify(SIMPLIFY_M) for line in lines_of(merged) if line.length >= SHORTEST_M]


def stairs_of(elements: list, quays: list, water, projection) -> list:
    shore = unary_union(quays)
    stairs = []
    for element in elements:
        if element.get("tags", {}).get("highway") != "steps" or element["type"] != "way":
            continue
        path = projection.path(element["geometry"])
        line = LineString(path)
        if line.distance(shore) > STAIRS_REACH_M:
            continue
        middle = line.interpolate(0.5, normalized=True)
        near = shore.interpolate(shore.project(middle))
        along = math.atan2(path[-1][0] - path[0][0], path[-1][1] - path[0][1])
        across = along + math.pi / 2
        probe = near.x + 4 * math.sin(across), near.y + 4 * math.cos(across)
        if not water.contains(LineString([probe, probe]).centroid):
            across += math.pi
        stairs.append({"kind": "water_stairs", "point": (near.x, near.y),
                       "heading": round(math.degrees(across) % 360, 1)})
    return stairs
