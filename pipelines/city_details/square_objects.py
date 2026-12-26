import csv
import json
import math

from geometry import area_of
from objects import furniture_of, lamps_of, number, street_lines
from shapely.geometry import LineString, Point
from shapely.ops import unary_union
from shapely.prepared import prep

LAMP_REACH_M = 3.0
GYM_REACH_M = 30.0
SAME_PLACE_M = 15.0
SAME_GYM_M = 40.0
IRON_FOUNTAIN_NAME = "Fonte"
IRON_FOUNTAIN_REACH_M = 6.0
NEW_KINDS = ("waste_basket", "shelter", "bandstand", "playground", "fitness_station")
STREET_FURNITURE = {"bus_stop", "recife_sign", "crab"}


def centre_point(element: dict, projection):
    if element["type"] == "node":
        return projection.metres(element["lon"], element["lat"])
    area = area_of(element, projection)
    if area is not None:
        return area.centroid.x, area.centroid.y
    path = projection.path(element.get("geometry", []))
    return LineString(path).centroid.coords[0] if len(path) > 1 else None


def heading_along(element: dict, projection) -> tuple[float, float]:
    area = area_of(element, projection) if element["type"] != "node" else None
    if area is None or area.geom_type != "Polygon":
        return 0.0, 0.0
    corners = list(area.minimum_rotated_rectangle.exterior.coords)[:4]
    edges = [(corners[i], corners[(i + 1) % 4]) for i in range(2)]
    a, b = max(edges, key=lambda edge: math.dist(*edge))
    return round(math.degrees(math.atan2(b[0] - a[0], b[1] - a[1])) % 360, 1), round(math.dist(a, b), 1)


def kind_of(tags: dict) -> str | None:
    if tags.get("amenity") == "waste_basket":
        return "waste_bin"
    if tags.get("amenity") == "shelter" and tags.get("shelter_type") != "public_transport":
        return "gazebo"
    if tags.get("leisure") == "bandstand" or tags.get("building") == "bandstand":
        return "bandstand"
    if tags.get("leisure") == "playground":
        return "playground"
    if tags.get("leisure") == "fitness_station":
        return "gym"
    if tags.get("tourism") == "artwork" and tags.get("name") == IRON_FOUNTAIN_NAME:
        return "iron_fountain"
    if tags.get("tourism") == "artwork" and tags.get("artwork_type") in ("sculpture", "installation", None):
        return "sculpture"
    return None


def gate_heading(node: dict, point, fences: list, outlines) -> float:
    lines = [line for line, ids in fences if node["id"] in ids] or [outlines]
    line = min(lines, key=lambda item: item.distance(Point(point)))
    best = line.geoms if hasattr(line, "geoms") else [line]
    near = min(best, key=lambda item: item.distance(Point(point)))
    along = near.project(Point(point))
    start, end = near.interpolate(max(along - 1, 0)), near.interpolate(min(along + 1, near.length))
    return round(math.degrees(math.atan2(end.x - start.x, end.y - start.y) + math.pi / 2) % 360, 1)


def fixtures_of(squares, elements: list, projection, keep_out, centre):
    near = prep(squares.near(1.5).difference(keep_out))
    fences = [(LineString(projection.path(e["geometry"])), set(e.get("nodes", [])))
              for e in elements if e["type"] == "way" and e.get("tags", {}).get("barrier") in ("fence", "wall")
              and len(e.get("geometry", [])) > 1]
    outlines = unary_union([part.exterior for part in squares.parts])
    for element in elements:
        tags = element.get("tags", {})
        point = centre_point(element, projection)
        if point is None or not near.contains(Point(point)):
            continue
        if element["type"] == "node" and tags.get("barrier") == "gate":
            yield {"kind": "gate", "point": point, "heading": gate_heading(element, point, fences, outlines)}
            continue
        kind = kind_of(tags)
        if kind is None or kind == "sculpture" and centre.contains(Point(point)):
            continue
        heading, length = heading_along(element, projection)
        item = {"kind": kind, "point": point, "heading": heading}
        if kind == "bandstand" and length:
            item["length_m"] = length
        yield item


def listed_gyms(paths: list, squares, projection, keep_out):
    reach = prep(squares.near(GYM_REACH_M).difference(keep_out))
    for path in paths:
        with path.open(encoding="utf-8-sig", newline="") as content:
            for row in csv.DictReader(content, delimiter=";"):
                try:
                    point = projection.metres(number(row["longitude"]), number(row["latitude"]))
                except ValueError:
                    continue
                if reach.contains(Point(point)):
                    yield {"kind": "gym", "point": point, "heading": 0.0}


def baobabs_of(path, squares, projection, keep_out):
    near = prep(squares.near(4.0).difference(keep_out))
    for feature in json.loads(path.read_text(encoding="utf-8"))["features"]:
        if feature["properties"].get("nmpopul") != "Baobá":
            continue
        point = projection.metres(*feature["geometry"]["coordinates"][:2])
        if near.contains(Point(point)):
            yield {"kind": "baobab", "point": point, "heading": 0.0}


def around_fountains(objects: list, elements: list, projection) -> list:
    basins = [area for element in elements if element.get("tags", {}).get("amenity") == "fountain"
              and element["type"] == "way" and (area := area_of(element, projection)) is not None]
    iron = [item for item in objects if item["kind"] == "iron_fountain"]
    for item in iron:
        for area in basins:
            if area.centroid.distance(Point(item["point"])) < IRON_FOUNTAIN_REACH_M:
                west, south, east, north = area.bounds
                item["length_m"] = round((east - west + north - south) / 2, 1)
    return [item for item in objects if item["kind"] != "fountain" or all(
        math.dist(item["point"], other["point"]) >= IRON_FOUNTAIN_REACH_M for other in iron)]


def apart(items: list, distances: dict) -> list:
    kept = []
    for item in items:
        gap = distances.get(item["kind"])
        if gap and any(other["kind"] == item["kind"] and math.dist(other["point"], item["point"]) < gap
                       for other in kept):
            continue
        kept.append(item)
    return kept


def square_objects(squares, elements: list, source, projection, keep_out, centre) -> list:
    outside = prep(squares.near(LAMP_REACH_M).difference(centre))
    furnished = prep(squares.near(1.5).difference(centre).difference(keep_out))
    streets = street_lines(elements, projection)
    objects = lamps_of(source / "lighting.csv", projection, outside, skip_spotlights=True)
    objects += [item for item in furniture_of(elements, streets, projection, furnished)
                if item["kind"] not in STREET_FURNITURE]
    fixtures = list(fixtures_of(squares, elements, projection, keep_out, centre))
    fixtures += listed_gyms([source / "gyms_city.csv", source / "gyms_recife.csv"], squares, projection, keep_out)
    objects += apart(fixtures, {"gym": SAME_GYM_M, "playground": SAME_PLACE_M})
    objects += baobabs_of(source / "listed_trees.geojson", squares, projection, keep_out)
    return around_fountains(objects, elements, projection)
