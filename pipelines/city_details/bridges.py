import math
from collections import defaultdict

from floors import width_of
from geometry import area_of, lines_of, polygons_of
from shapely.geometry import LineString, Point
from shapely.ops import unary_union

LANE_M = 3.3
SIDEWALKS_M = 4.0
FOOT_WIDTH_M = 3.0
PIER_SPACING_M = 24.0
PIER_END_MARGIN_M = 8.0
SHORTEST_BRIDGE_M = 20.0
CLOSING_M = 20.0
STYLES = {
    "Ponte Maurício de Nassau": "nassau",
    "Ponte da Boa Vista": "lattice",
}
NAMES = {"Ponte Conde Maurício de Nassau": "Ponte Maurício de Nassau"}


def carriage_width(tags: dict) -> float:
    if tags["highway"] in ("footway", "cycleway", "path"):
        return width_of(tags, FOOT_WIDTH_M)
    lanes = tags.get("lanes", "2")
    return width_of(tags, (int(lanes) if lanes.isdigit() else 2) * LANE_M + SIDEWALKS_M)


def over_water(line, water) -> bool:
    return line.intersection(water).length > 0.25 * line.length


def axis_of(outline, ways: list) -> list:
    rectangle = outline.minimum_rotated_rectangle
    corners = list(rectangle.exterior.coords)[:4]
    edges = [(corners[i], corners[(i + 1) % 4]) for i in range(4)]
    edges.sort(key=lambda edge: math.dist(*edge))
    ends = [((a[0] + b[0]) / 2, (a[1] + b[1]) / 2) for a, b in edges[:2]]
    return ends


def piers_of(axis, outline, water) -> list:
    line = LineString(axis)
    count = max(int(line.length // PIER_SPACING_M), 1)
    spacing = line.length / (count + 1) if line.length < 2 * PIER_SPACING_M else line.length / count
    heading = math.atan2(axis[1][0] - axis[0][0], axis[1][1] - axis[0][1])
    across = (math.cos(heading), -math.sin(heading))
    piers = []
    at = spacing
    while at < line.length - PIER_END_MARGIN_M:
        middle = line.interpolate(at)
        cut = LineString([(middle.x - 40 * across[0], middle.y - 40 * across[1]),
                          (middle.x + 40 * across[0], middle.y + 40 * across[1])]).intersection(outline)
        width = max((part.length for part in lines_of(cut)), default=0.0)
        if width > 1 and water.contains(Point(middle.x, middle.y)):
            piers.append({"point": (middle.x, middle.y), "along_m": round(at, 2), "width_m": round(width - 1.0, 2)})
        at += spacing
    return piers


def build_bridges(elements: list, water, projection) -> list:
    outlines, ways = [], []
    for element in elements:
        tags = element.get("tags", {})
        if tags.get("man_made") == "bridge" and (area := area_of(element, projection)) is not None:
            outlines.append((tags.get("name"), area))
        elif element["type"] == "way" and tags.get("bridge") == "yes" and "highway" in tags:
            path = projection.path(element["geometry"])
            ways.append((tags.get("name"), tags, LineString(path)))
    loose = defaultdict(list)
    for name, tags, line in ways:
        if not any(area.buffer(3).intersects(line) for _, area in outlines):
            loose[name or f"way {len(loose)}"].append((tags, line))
    loose_count = 0
    for name, parts in loose.items():
        area = unary_union([line.buffer(carriage_width(tags) / 2, cap_style="flat") for tags, line in parts])
        parts_found = [(name, part) for part in polygons_of(area)]
        outlines += parts_found
        loose_count += len(parts_found)
    closed = water.buffer(CLOSING_M).buffer(-CLOSING_M)
    mapped = len(outlines) - loose_count
    bridges = []
    for index, (name, outline) in enumerate(outlines):
        inside = [line for _, _, line in ways if outline.buffer(3).intersects(line)]
        if not inside or index >= mapped and not over_water(outline.exterior, closed):
            continue
        if name and name.startswith("Viaduto"):
            continue
        name = NAMES.get(name, name)
        axis = axis_of(outline, inside)
        if math.dist(*axis) < SHORTEST_BRIDGE_M:
            continue
        outline = outline.simplify(0.3)
        bridges.append({"name": None if not name or name.startswith("way ") else name,
                        "outline": outline, "axis": axis, "style": STYLES.get(name, "plain"),
                        "piers": piers_of(axis, outline, closed)})
    return bridges
