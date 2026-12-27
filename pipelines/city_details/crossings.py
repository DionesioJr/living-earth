import math

from shapely.geometry import Point
from street_index import DRAW_ORDER, Street, StreetIndex, frame_at, heading_to

PAINTED = {"marked", "zebra", "traffic_signals"}
ON_STREET_M = 2.5
SAME_CROSSING_M = 6.0
LENGTH_M = 3.0
WIDE_LENGTH_M = 4.0
WIDE_HALF_M = 6.0
STOP_GAP_M = 1.6
STOP_WIDTH_M = 0.4
ARROW_SPACING_M = {False: 30.0, True: 50.0}
ARROW_HALF_M = {False: 2.5, True: 3.75}
FAST = {"motorway", "trunk"}
PATCH_EDGE_M = 0.2


def is_painted(tags: dict) -> bool:
    if tags.get("highway") != "crossing":
        return False
    markings = tags.get("crossing:markings")
    if markings == "no" or tags.get("crossing") == "unmarked":
        return False
    return markings is not None or tags.get("crossing") in PAINTED


def arrow_overlap(street: Street, along: float, low: float, high: float) -> tuple[float, float]:
    if not street.oneway or street.paint_from_m is None:
        return low, high
    fast = street.kind in FAST
    spacing, half = ARROW_SPACING_M[fast], ARROW_HALF_M[fast]
    at = street.paint_from_m + along
    nearest = (math.floor(at / spacing) + 0.5) * spacing
    for centre in (nearest - spacing, nearest, nearest + spacing):
        first, last = centre - half - at, centre + half - at
        if first < high and last > low:
            low, high = min(low, first - PATCH_EDGE_M), max(high, last + PATCH_EDGE_M)
    return low, high


def crossing_at(point: tuple, tags: dict, index: StreetIndex) -> dict | None:
    found = [(distance, number, street) for number, (street, distance) in enumerate(index.near(point, ON_STREET_M))
             if street.drivable and not street.bridge]
    if not found:
        return None
    street = min(found)[2]
    along = street.line.project(Point(point))
    centre, (east, north) = frame_at(street.line, along)
    length = WIDE_LENGTH_M if street.half >= WIDE_HALF_M else LENGTH_M
    signals = tags.get("crossing") == "traffic_signals"
    stop = "none" if not signals else "forward" if street.oneway else "both"
    reach = length / 2 + STOP_GAP_M + STOP_WIDTH_M if signals else length / 2 + PATCH_EDGE_M
    low = -reach if signals else -length / 2 - PATCH_EDGE_M
    high = reach if stop == "both" else length / 2 + PATCH_EDGE_M
    low, high = arrow_overlap(street, along, low, high)
    return {"point": centre, "heading": heading_to((0.0, 0.0), (east, north)), "width_m": round(street.half * 2, 2),
            "length_m": length, "order": DRAW_ORDER.get(street.kind, 6), "stop": stop,
            "patch_m": [round(low, 2), round(high, 2)]}


def build_crossings(elements: list, projection, frame, index: StreetIndex) -> tuple[list, int]:
    crossings, unplaced = [], 0
    for element in elements:
        tags = element.get("tags", {})
        if element["type"] != "node" or not is_painted(tags):
            continue
        point = projection.metres(element["lon"], element["lat"])
        if not frame.contains(Point(point)):
            continue
        crossing = crossing_at(point, tags, index)
        if crossing is None:
            unplaced += 1
        elif not any(math.dist(other["point"], crossing["point"]) < SAME_CROSSING_M for other in crossings):
            crossings.append(crossing)
    return crossings, unplaced
