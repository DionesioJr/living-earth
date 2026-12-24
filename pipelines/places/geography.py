import math
from collections import defaultdict
from collections.abc import Iterator

from shapely import maximum_inscribed_circle
from shapely.geometry import shape

Point = tuple[float, float]
EARTH_RADIUS_KM = 6371.0088
SIMPLIFICATION_DEGREES = 0.02


def distance_km(start: Point, end: Point) -> float:
    west, south, east, north = map(math.radians, (*start, *end))
    chord = math.sin((north - south) / 2) ** 2 + math.cos(south) * math.cos(north) * math.sin((east - west) / 2) ** 2
    return 2 * EARTH_RADIUS_KM * math.asin(math.sqrt(min(1.0, chord)))


def label_point(geometry: dict) -> tuple[Point, float]:
    parts = shape(geometry)
    largest = max(getattr(parts, "geoms", [parts]), key=lambda part: part.area)
    simplified = largest.simplify(SIMPLIFICATION_DEGREES)
    body = simplified if simplified.is_valid and simplified.area else largest.buffer(0)
    circle = maximum_inscribed_circle(body, max(body.area**0.5 / 100, 1e-4))
    return circle.coords[0], largest.area


class NearbyIndex:
    def __init__(self):
        self.cells = defaultdict(list)

    def add(self, point: Point, item: dict) -> None:
        self.cells[math.floor(point[0]), math.floor(point[1])].append((point, item))

    def find(self, point: Point, limit_km: float) -> Iterator[tuple[float, dict]]:
        reach = limit_km / 111.0
        rows = range(math.floor(point[1] - reach), math.floor(point[1] + reach) + 1)
        width = min(180.0, reach / max(0.01, math.cos(math.radians(min(89.0, abs(point[1]) + reach)))))
        columns = range(math.floor(point[0] - width), math.floor(point[0] + width) + 1)
        for column in {(column + 180) % 360 - 180 for column in columns}:
            for row in rows:
                for other, item in self.cells.get((column, row), ()):
                    if (distance := distance_km(point, other)) <= limit_km:
                        yield distance, item
