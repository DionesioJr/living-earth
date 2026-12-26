import csv
import itertools
import math

from floors import STREET_WIDTH_M, width_of
from geometry import area_of
from shapely.geometry import LineString, Point

LAMPS = {"LAMPIÃO": "lantern", "GLOBO": "globe", "PÉTALA": "petal", "REFLETOR": "floodlight"}
SKIPPED_LAMPS = {"PAREDE", "ARANDELA", "PISO DECORATIVO", "RGB", "RGB PROJETOR"}
ARM_POLES = {"POSTE GIRAFA", "POSTE GIRAFA DUPLO", "POSTE CURIA", "PONTA DE BRAÇO"}
MERGE_M = 1.5
SPOTLIGHT_W = 60.0
BUSTS = {"bust"}
NAMED_KINDS = {
    "Barão do Rio Branco": "rio_branco",
    "Coluna de Cristal": "crystal_column",
    "Caranguejo da Rua da Aurora": "crab",
}
SIGNAL_KERB_M = 0.8


def number(text: str) -> float:
    return float(text.strip().rstrip(",").replace(",", "."))


def lamps_of(path, projection, frame, skip_spotlights=False):
    seen = {}
    with path.open(encoding="utf-8-sig", newline="") as content:
        for row in csv.DictReader(content, delimiter=";"):
            try:
                point = projection.metres(number(row["longitude"]), number(row["latitude"]))
            except ValueError:
                continue
            if not frame.contains(Point(point)) or row["tipo_lampa"] == "DESATIVADO" or row["tipo_lumin"] in SKIPPED_LAMPS:
                continue
            if skip_spotlights and row["tipo_lumin"] == "REFLETOR" and number(row["potencia"] or "0") <= SPOTLIGHT_W:
                continue
            key = round(point[0] / MERGE_M), round(point[1] / MERGE_M)
            kind = LAMPS.get(row["tipo_lumin"]) or ("arm" if row["tipo_de_po"] in ARM_POLES else "lamp")
            seen.setdefault(key, {"kind": kind, "point": point})
    return list(seen.values())


def nearest_segment(point, lines):
    best = min(lines, key=lambda item: item[0].distance(Point(point)), default=None)
    if best is None:
        return None
    line, tags = best
    along = line.project(Point(point))
    start, end = line.interpolate(max(along - 1, 0)), line.interpolate(min(along + 1, line.length))
    return line, tags, math.atan2(end.x - start.x, end.y - start.y)


def heading_degrees(angle: float) -> float:
    return round(math.degrees(angle) % 360, 1)


def signals_of(elements, streets, projection, frame):
    for element in elements:
        tags = element.get("tags", {})
        if element["type"] != "node" or tags.get("highway") != "traffic_signals":
            continue
        point = projection.metres(element["lon"], element["lat"])
        found = nearest_segment(point, streets)
        if not frame.contains(Point(point)) or not found:
            continue
        _, way, angle = found
        offset = width_of(way, STREET_WIDTH_M.get(way["highway"], 6.0)) / 2 + SIGNAL_KERB_M
        side = (math.cos(angle) * offset, -math.sin(angle) * offset)
        yield {"kind": "signal", "point": (point[0] + side[0], point[1] + side[1]),
               "heading": heading_degrees(angle + math.pi)}


def monument_kind(tags: dict) -> str | None:
    name = tags.get("name", "")
    if name in NAMED_KINDS:
        return NAMED_KINDS[name]
    if tags.get("man_made") == "flagpole" or name.startswith("Bandeira"):
        return "flagpole"
    if tags.get("man_made") == "obelisk" or name.startswith("Obelisco"):
        return "obelisk"
    if tags.get("amenity") == "fountain":
        return "fountain"
    if tags.get("memorial") in BUSTS or name.startswith("Busto"):
        return "bust"
    if tags.get("memorial") == "statue" or tags.get("artwork_type") == "statue":
        return "statue"
    if tags.get("historic") in ("monument", "memorial") and tags.get("memorial") != "plaque":
        return "monument"
    return None


def facing(point, streets) -> float:
    found = nearest_segment(point, streets)
    if not found:
        return 0.0
    line = found[0]
    near = line.interpolate(line.project(Point(point)))
    return heading_degrees(math.atan2(near.x - point[0], near.y - point[1]))


def centre_of(element, projection):
    if element["type"] == "node":
        return projection.metres(element["lon"], element["lat"])
    area = area_of(element, projection)
    path = projection.path(element.get("geometry", []))
    if area is not None:
        return area.centroid.x, area.centroid.y
    return LineString(path).centroid.coords[0] if len(path) > 1 else None


def furniture_of(elements, streets, projection, frame):
    for element in elements:
        tags = element.get("tags", {})
        point = centre_of(element, projection)
        if point is None or not frame.contains(Point(point)):
            continue
        if tags.get("highway") == "bus_stop":
            yield {"kind": "bus_stop", "point": point, "heading": facing(point, streets),
                   "shelter": tags.get("shelter") == "yes"}
        elif tags.get("amenity") == "bench":
            path = projection.path(element.get("geometry", []))
            heading = facing(point, streets)
            if len(path) > 1:
                heading = heading_degrees(math.atan2(path[-1][0] - path[0][0], path[-1][1] - path[0][1]) + math.pi / 2)
            yield {"kind": "bench", "point": point, "heading": heading}
        elif tags.get("name") == "Recife" and tags.get("tourism") == "artwork":
            corners = projection.path(element["geometry"])
            edges = sorted(itertools.pairwise(corners), key=lambda edge: -math.dist(*edge))
            (a, b) = edges[0]
            across = math.atan2(b[0] - a[0], b[1] - a[1]) + math.pi / 2
            if math.cos(across) < 0:
                across += math.pi
            yield {"kind": "recife_sign", "point": point, "heading": heading_degrees(across),
                   "length_m": round(math.dist(a, b), 1)}
        elif kind := monument_kind(tags):
            yield {"kind": kind, "point": point, "heading": facing(point, streets)}


def street_lines(elements, projection):
    return [(LineString(projection.path(e["geometry"])), e["tags"]) for e in elements
            if e["type"] == "way" and e.get("tags", {}).get("highway") in STREET_WIDTH_M]


def build_objects(elements, lighting, projection, frame) -> list:
    streets = street_lines(elements, projection)
    objects = lamps_of(lighting, projection, frame, skip_spotlights=True)
    objects += signals_of(elements, streets, projection, frame)
    objects += furniture_of(elements, streets, projection, frame)
    return objects
