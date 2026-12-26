import math

from floors import is_at_ground
from shapely import STRtree
from shapely.geometry import LineString, Point

DRAWN_WIDTH_M = {
    "motorway": 11.0, "trunk": 11.0, "primary": 10.0, "secondary": 9.0, "tertiary": 8.0, "unclassified": 7.0,
    "residential": 7.0, "road": 7.0, "busway": 7.0, "motorway_link": 6.0, "trunk_link": 6.0, "primary_link": 5.5,
    "secondary_link": 5.5, "tertiary_link": 5.5, "living_street": 5.0, "service": 4.5,
}
NARROWEST_LANE_M = 2.7
MOST_LANES = 7
LARGEST_WIDTH_OVER_DEFAULT = 3.0
WIDEST_REACH_M = 18.0
BESIDE_KERB_M = 0.6
MOST_MOVES = 4
STANDING = {"lamp", "arm", "lantern", "globe", "petal", "floodlight", "signal", "bus_stop"}


def drawn_width(tags: dict) -> float:
    default = DRAWN_WIDTH_M[tags["highway"]]
    try:
        width = float(tags.get("width", "").replace(",", "."))
        if 0 < width <= default * LARGEST_WIDTH_OVER_DEFAULT:
            return width
    except ValueError:
        pass
    lanes = tags.get("lanes", "")
    count = int(lanes) if lanes.isdigit() and int(lanes) <= MOST_LANES else 0
    return max(default, count * NARROWEST_LANE_M)


class Streets:
    def __init__(self, elements: list, projection):
        ways = [e for e in elements if e["type"] == "way" and e.get("tags", {}).get("highway") in DRAWN_WIDTH_M
                and is_at_ground(e["tags"]) and len(e.get("geometry", [])) > 1]
        self.lines = [LineString(projection.path(way["geometry"])) for way in ways]
        self.halves = [drawn_width(way["tags"]) / 2 for way in ways]
        self.tree = STRtree(self.lines)

    def deepest(self, point: tuple):
        spot = Point(point)
        found = [(self.halves[index] - self.lines[index].distance(spot), index)
                 for index in self.tree.query(spot.buffer(WIDEST_REACH_M))]
        return max(found, default=(-math.inf, -1))

    def beside(self, point: tuple):
        moved = point
        for _ in range(MOST_MOVES):
            depth, index = self.deepest(moved)
            if depth <= 0:
                return moved
            line, half = self.lines[index], self.halves[index]
            along = line.project(Point(moved))
            near = line.interpolate(along)
            start, end = line.interpolate(max(along - 1, 0)), line.interpolate(min(along + 1, line.length))
            length = math.hypot(end.x - start.x, end.y - start.y) or 1.0
            across = (end.y - start.y) / length, (start.x - end.x) / length
            side = (moved[0] - near.x) * across[0] + (moved[1] - near.y) * across[1]
            reach = math.copysign(half + BESIDE_KERB_M, side)
            moved = near.x + across[0] * reach, near.y + across[1] * reach
        return moved if self.deepest(moved)[0] <= 0 else None


def clear_the_streets(objects: list, elements: list, projection) -> dict:
    streets = Streets(elements, projection)
    result = {"moved": 0, "kept_in_street": 0}
    for item in objects:
        if item["kind"] not in STANDING:
            continue
        beside = streets.beside(item["point"])
        if beside is None:
            result["kept_in_street"] += 1
        elif beside != item["point"]:
            item["point"] = beside
            result["moved"] += 1
    return result
