import math

from geometry import area_of, polygons_of
from shapely.geometry import LineString, Point, Polygon

LINE_M = 0.1
WIDE_LINE_M = 0.18
INSET_M = 0.4
LARGE_PITCH_M = 60.0
FOOTBALL = {"soccer", "futsal", "handball", "soccer;futsal", "futsal;soccer"}
MULTI = {"multi", "soccer;basketball;volleyball", "futsal;basketball;volleyball", "soccer;basketball",
         "basketball;soccer", "futsal;volleyball", "soccer;volleyball"}
NETTED = {"volleyball", "beachvolleyball", "footvolley", "tennis", "beach_tennis", "footvolley;volleyball"}


class Court:
    def __init__(self, area: Polygon):
        corners = list(area.minimum_rotated_rectangle.exterior.coords)[:4]
        edges = [(corners[i], corners[(i + 1) % 4]) for i in range(4)]
        long = max(edges, key=lambda edge: math.dist(*edge))
        self.length = math.dist(*long)
        self.width = min(math.dist(*edge) for edge in edges)
        centre = area.minimum_rotated_rectangle.centroid
        self.centre = (centre.x, centre.y)
        self.along = ((long[1][0] - long[0][0]) / self.length, (long[1][1] - long[0][1]) / self.length)
        self.across = (-self.along[1], self.along[0])

    def at(self, forward: float, side: float) -> tuple:
        return (self.centre[0] + self.along[0] * forward + self.across[0] * side,
                self.centre[1] + self.along[1] * forward + self.across[1] * side)

    def heading(self, sign: float) -> float:
        return round(math.degrees(math.atan2(self.along[0] * sign, self.along[1] * sign)) % 360, 1)


def circle(court: Court, forward: float, radius: float, sweep=(0.0, math.tau)) -> list:
    start, end = sweep
    return [court.at(forward + radius * math.cos(start + (end - start) * i / 24),
                     radius * math.sin(start + (end - start) * i / 24)) for i in range(25)]


def box_lines(court: Court, half_length: float, half_width: float) -> list:
    corners = [court.at(x, y) for x, y in ((-half_length, -half_width), (half_length, -half_width),
                                           (half_length, half_width), (-half_length, half_width))]
    return [corners + corners[:1]]


def markings(court: Court, sport: str) -> tuple[list, list]:
    half, side = court.length / 2 - INSET_M, court.width / 2 - INSET_M
    lines = box_lines(court, half, side)
    lines.append([court.at(0, -side), court.at(0, side)])
    objects = []
    if sport in FOOTBALL | MULTI:
        large = court.length >= LARGE_PITCH_M
        radius = 9.15 if large else min(3.0, side * 0.4)
        lines.append(circle(court, 0, radius))
        depth, reach = (16.5, min(20.15, side * 0.8)) if large else (min(6.0, half * 0.3), side * 0.6)
        for sign in (-1, 1):
            lines.append([court.at(sign * half, -reach), court.at(sign * (half - depth), -reach),
                          court.at(sign * (half - depth), reach), court.at(sign * half, reach)])
            objects.append(("goal_large" if large else "goal", court.at(sign * half, 0), court.heading(-sign)))
    if sport == "basketball" or sport in MULTI:
        radius = min(1.8, side * 0.3)
        lines.append(circle(court, 0, radius))
        deep, wide = min(5.8, half * 0.42), min(2.45, side * 0.4)
        for sign in (-1, 1):
            lines.append([court.at(sign * half, -wide), court.at(sign * (half - deep), -wide),
                          court.at(sign * (half - deep), wide), court.at(sign * half, wide)])
            sweep = (math.pi / 2, 3 * math.pi / 2) if sign > 0 else (-math.pi / 2, math.pi / 2)
            lines.append(circle(court, sign * (half - deep), radius, sweep))
            objects.append(("hoop", court.at(sign * (half - 1.2), 0), court.heading(-sign)))
    if sport in NETTED:
        objects.append(("net", court.at(0, 0), court.heading(1)))
        for sign in (-1, 1):
            lines.append([court.at(sign * half / 3, -side), court.at(sign * half / 3, side)])
    return lines, objects


def courts_of(elements: list, projection, squares) -> tuple[list, list]:
    paint, objects = [], []
    for element in elements:
        tags = element.get("tags", {})
        sport = tags.get("sport")
        if tags.get("leisure") != "pitch" or sport not in FOOTBALL | MULTI | NETTED | {"basketball"}:
            continue
        area = area_of(element, projection)
        if area is None:
            continue
        for part in polygons_of(area):
            if not squares.prepared.intersects(Point(part.centroid.x, part.centroid.y)):
                continue
            court = Court(part)
            if court.width < 4:
                continue
            lines, found = markings(court, sport)
            width = WIDE_LINE_M if court.length >= LARGE_PITCH_M else LINE_M
            paint += [LineString(line).buffer(width / 2, cap_style="square", join_style="mitre") for line in lines]
            objects += [{"kind": kind, "point": point, "heading": heading,
                         **({"length_m": round(court.width, 1)} if kind == "net" else {})}
                        for kind, point, heading in found]
    return paint, objects
