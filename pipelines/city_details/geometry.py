import math

from shapely.geometry import LineString, MultiPolygon, Polygon
from shapely.ops import linemerge, polygonize, unary_union
from shapely.validation import make_valid

METRES_PER_DEGREE_LATITUDE = 110_574.0
METRES_PER_DEGREE_AT_EQUATOR = 111_320.0


class Projection:
    def __init__(self, bounds: tuple[float, float, float, float]):
        west, south, east, north = bounds
        self.longitude, self.latitude = (west + east) / 2, (south + north) / 2
        self.east_scale = METRES_PER_DEGREE_AT_EQUATOR * math.cos(math.radians(self.latitude))

    def metres(self, longitude: float, latitude: float) -> tuple[float, float]:
        return ((longitude - self.longitude) * self.east_scale,
                (latitude - self.latitude) * METRES_PER_DEGREE_LATITUDE)

    def degrees(self, point: tuple[float, float]) -> list[float]:
        x, y = point[0], point[1]
        return [round(x / self.east_scale + self.longitude, 7), round(y / METRES_PER_DEGREE_LATITUDE + self.latitude, 7)]

    def path(self, geometry: list[dict]) -> list[tuple[float, float]]:
        return [self.metres(node["lon"], node["lat"]) for node in geometry]

    def geojson(self, geometry: dict):
        parts = geometry["coordinates"] if geometry["type"] == "MultiPolygon" else [geometry["coordinates"]]
        polygons = [
            Polygon([self.metres(*p[:2]) for p in rings[0]], [[self.metres(*p[:2]) for p in r] for r in rings[1:]])
            for rings in parts
        ]
        return make_valid(unary_union([make_valid(polygon) for polygon in polygons]))


def polygons_of(geometry):
    if geometry.is_empty:
        return
    if isinstance(geometry, Polygon):
        yield geometry
    elif isinstance(geometry, MultiPolygon) or hasattr(geometry, "geoms"):
        for part in geometry.geoms:
            yield from polygons_of(part)


def lines_of(geometry):
    if geometry.is_empty:
        return
    if isinstance(geometry, LineString):
        yield geometry
    elif hasattr(geometry, "geoms"):
        for part in geometry.geoms:
            yield from lines_of(part)


def area_of(element: dict, projection: Projection):
    if element["type"] == "way":
        path = projection.path(element.get("geometry", []))
        if len(path) < 4 or path[0] != path[-1]:
            return None
        return make_valid(Polygon(path))
    if element["type"] != "relation":
        return None
    rings = {"outer": [], "inner": []}
    for member in element.get("members", []):
        if member["type"] == "way" and member.get("geometry") and member.get("role") in rings:
            rings[member["role"]].append(LineString(projection.path(member["geometry"])))
    closed = {role: unary_union(list(polygonize(linemerge(lines) if len(lines) > 1 else lines[0])))
              for role, lines in rings.items() if lines}
    if "outer" not in closed or closed["outer"].is_empty:
        return None
    return make_valid(closed["outer"].difference(closed["inner"]) if "inner" in closed else closed["outer"])
