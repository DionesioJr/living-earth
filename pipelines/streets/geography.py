import math

Point = tuple[float, float]
EARTH_RADIUS = 6_371_008.8


def distance(start: Point, end: Point) -> float:
    west, south, east, north = map(math.radians, (*start, *end))
    chord = math.sin((north - south) / 2) ** 2 + math.cos(south) * math.cos(north) * math.sin((east - west) / 2) ** 2
    return 2 * EARTH_RADIUS * math.asin(math.sqrt(chord))
