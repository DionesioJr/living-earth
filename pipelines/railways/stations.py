import json
import math
import zlib

import numpy
import shapely
from shapely import LineString, Point, Polygon, box
from shapely.ops import substring, unary_union
from shapely.strtree import STRtree

from network import OPERATIONAL

SAME_STATION_M = 300.0
STATION_TRACK_M = 60.0
PLATFORM_TRACK_M = 40.0
ILLUSTRATIVE_LENGTH_M = 100.0
TRACK_CLEARANCE_M = 1.7
EDGE_REACH_M = 2.6
PLATFORM_HEIGHT_M = {"subway": 1.75, "rail": 1.35, "light_rail": 1.35, "narrow_gauge": 1.25, "tram": 1.0}
ROOF_SHARE = 0.8
ROOF_CLEARANCE_M = 3.6
POST_SPACING_M = 9.0
SHED_KINDS = ("roof", "transportation", "train_station", None)
LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL
BUILDING_REACH_DEGREES = 0.004


def centre_of(element: dict, plane) -> numpy.ndarray | None:
    if "lat" in element:
        return plane.metres([element])[0]
    points = element.get("geometry") or [
        p for member in element.get("members", []) for p in member.get("geometry", [])
    ]
    return plane.metres(points).mean(axis=0) if points else None


def is_station(tags: dict) -> bool:
    if tags.get("railway") in ("station", "halt"):
        return True
    rail = tags.get("train") == "yes" or tags.get("subway") == "yes" or tags.get("station") in ("subway", "light_rail")
    return tags.get("public_transport") == "station" and rail


def read_stations(elements: list, plane, index) -> list[dict]:
    found = []
    for element in sorted(elements, key=lambda e: e["type"] != "node"):
        tags = element.get("tags", {})
        name = tags.get("name")
        if not name or not is_station(tags) or (centre := centre_of(element, plane)) is None:
            continue
        near = index.nearest(centre)
        if tags.get("station") == "subway" or tags.get("subway") == "yes":
            metro = [i for i in index.tree.query(Point(centre), predicate="dwithin", distance=STATION_TRACK_M)
                     if index.owner[i].kind == "subway"]
            near = min(metro, key=lambda i: numpy.linalg.norm(index.points[i] - centre), default=near)
        track = index.owner[near]
        if numpy.linalg.norm(index.points[near] - centre) > STATION_TRACK_M or track.kind not in OPERATIONAL:
            continue
        if any(s["name"] == name and numpy.linalg.norm(s["point"] - centre) < SAME_STATION_M for s in found):
            continue
        found.append({"name": name, "point": centre, "kind": track.kind, "near": int(near)})
    return found


def largest(shape) -> Polygon | None:
    parts = [p for p in shapely.get_parts(shape) if p.geom_type == "Polygon" and p.area > 40]
    return max(parts, key=lambda p: p.area) if parts else None


def mapped_platforms(elements: list, plane, index, clearance) -> list[Polygon]:
    platforms = []
    for element in elements:
        tags = element.get("tags", {})
        by_rail = tags.get("railway") == "platform" or (
            tags.get("public_transport") == "platform" and "yes" in (tags.get("train"), tags.get("subway"))
        )
        if element["type"] != "way" or not by_rail or len(element["geometry"]) < 2:
            continue
        points = plane.metres(element["geometry"])
        closed = len(points) > 3 and numpy.allclose(points[0], points[-1])
        shape = Polygon(points) if closed else LineString(points).buffer(2.2, cap_style="flat")
        shape = largest(shapely.make_valid(shape).difference(clearance))
        if shape is None:
            continue
        near = index.nearest(shape.centroid.coords[0])
        if Point(index.points[near]).distance(shape) < PLATFORM_TRACK_M:
            platforms.append(shape)
    merged = unary_union(platforms)
    return [p for p in shapely.get_parts(merged) if p.geom_type == "Polygon"]


def cross_offsets(station: dict, axis: LineString, normal: numpy.ndarray, tracks: list) -> list[float]:
    middle = numpy.array(axis.interpolate(axis.project(Point(station["point"]))).coords[0])
    cut = LineString([middle - normal * 30, middle + normal * 30])
    offsets = []
    for track in tracks:
        if track.tunnel or track.kind not in OPERATIONAL or not track.line.intersects(cut):
            continue
        for spot in shapely.get_parts(track.line.intersection(cut)):
            if spot.geom_type == "Point":
                offsets.append(float(numpy.dot(numpy.array(spot.coords[0]) - middle, normal)))
    ordered = sorted(offsets)
    return [o for i, o in enumerate(ordered) if not i or o - ordered[i - 1] > 1.0]


def illustrative_platforms(station: dict, tracks: list, index, clearance) -> list[Polygon]:
    track = index.owner[station["near"]]
    line = track.line
    for other in tracks:
        if other is not track and other.kind == track.kind and line.length < ILLUSTRATIVE_LENGTH_M * 2:
            ends = [other.line.distance(Point(line.coords[i])) for i in (0, -1)]
            if min(ends) < 0.1:
                merged = shapely.line_merge(unary_union([line, other.line]))
                line = merged if merged.geom_type == "LineString" else line
    at = line.project(Point(station["point"]))
    start = max(0.0, min(at - ILLUSTRATIVE_LENGTH_M / 2, line.length - ILLUSTRATIVE_LENGTH_M))
    axis = substring(line, start, min(line.length, start + ILLUSTRATIVE_LENGTH_M))
    if axis.length < 30:
        return []
    heading = numpy.subtract(axis.coords[-1], axis.coords[0])
    normal = numpy.array([-heading[1], heading[0]]) / numpy.linalg.norm(heading)
    offsets = cross_offsets(station, axis, normal, tracks) or [0.0]
    spans = []
    for low, high in zip(offsets, offsets[1:]):
        if high - low >= 7.0:
            width = min(high - low - 2 * TRACK_CLEARANCE_M, 8.0)
            spans.append(((low + high) / 2, width))
    if not spans:
        spans = [(offsets[0] - TRACK_CLEARANCE_M - 1.75, 3.5), (offsets[-1] + TRACK_CLEARANCE_M + 1.75, 3.5)]
    platforms = []
    for offset, width in spans:
        side = axis.offset_curve(offset) if abs(offset) > 0.05 else axis
        shape = largest(side.buffer(width / 2, cap_style="flat").difference(clearance))
        if shape is not None:
            platforms.append(shape)
    return platforms


def long_axis(shape: Polygon) -> tuple[numpy.ndarray, numpy.ndarray, float, float]:
    corners = numpy.array(shape.minimum_rotated_rectangle.exterior.coords[:4])
    first, second = corners[1] - corners[0], corners[2] - corners[1]
    along, width = (first, numpy.linalg.norm(second)) if numpy.linalg.norm(first) >= numpy.linalg.norm(second) else (
        second, numpy.linalg.norm(first))
    length = float(numpy.linalg.norm(along))
    return corners.mean(axis=0), along / length, length, float(width)


def roof_of(shape: Polygon) -> tuple[Polygon | None, list]:
    centre, along, length, width = long_axis(shape)
    half = along * length * ROOF_SHARE / 2
    side = numpy.array([-along[1], along[0]]) * (width + 2)
    window = Polygon([centre - half - side, centre + half - side, centre + half + side, centre - half + side])
    roof = largest(shape.intersection(window))
    if roof is None:
        return None, []
    axis = LineString([centre - half, centre + half])
    posts = []
    inner = roof.buffer(-0.4)
    count = max(1, int(axis.length // POST_SPACING_M))
    for step in range(count + 1):
        at = axis.interpolate(step / count, normalized=True)
        cut = LineString([numpy.array(at.coords[0]) - side, numpy.array(at.coords[0]) + side])
        inside = inner.intersection(cut)
        for part in shapely.get_parts(inside):
            if part.geom_type == "LineString" and part.length > 0:
                posts.append(numpy.array(part.interpolate(0.5, normalized=True).coords[0]))
    return roof.simplify(0.2), posts


def platform_edges(shape: Polygon, index) -> list:
    ring = shapely.segmentize(shapely.orient_polygons(shape).exterior, 6.0)
    coords = numpy.array(ring.coords)
    edges = []
    for start, end in zip(coords, coords[1:]):
        middle = (start + end) / 2
        near = index.nearest(middle)
        track = index.owner[near]
        if track.line.distance(Point(middle)) < EDGE_REACH_M:
            edges.append((start, end))
    return edges


def nearby_buildings(folder, plane, points: list) -> list[dict]:
    tiles, spots = set(), [plane.degrees(point) for point in points]
    for longitude, latitude in spots:
        x, y = math.floor((longitude + 180) / TILE_DEGREES), math.floor((90 - latitude) / TILE_DEGREES)
        tiles.update((x + dx, y + dy) for dx in (-1, 0, 1) for dy in (-1, 0, 1))
    found = []
    for x, y in sorted(tiles):
        path = folder / str(x) / f"{y}.bin"
        if not path.exists():
            continue
        for building in json.loads(zlib.decompress(path.read_bytes()))["buildings"]:
            longitude, latitude = building["rings"][0][0]
            if all(abs(longitude - a) > BUILDING_REACH_DEGREES or abs(latitude - b) > BUILDING_REACH_DEGREES
                   for a, b in spots):
                continue
            ring = plane.metres([{"lon": p[0], "lat": p[1]} for p in building["rings"][0]])
            found.append({"id": building["id"], "kind": building["kind"], "shape": shapely.make_valid(Polygon(ring))})
    return found


def covering_buildings(buildings: list, platforms: list, clearance) -> list[dict]:
    if not platforms:
        return []
    decks = unary_union(platforms)
    taken = unary_union([clearance.intersection(decks.buffer(60)), decks])
    shapely.prepare(taken)
    tree = STRtree(platforms)
    found = []
    for building in buildings:
        shape = building["shape"]
        near = tree.query(shape, predicate="dwithin", distance=25.0)
        if not len(near):
            continue
        covers = any(shape.intersection(platforms[i]).area > 0.3 * platforms[i].area for i in near)
        share = shape.intersection(taken).area / max(shape.area, 1.0) if taken.intersects(shape) else 0.0
        if covers or share > (0.12 if building["kind"] in SHED_KINDS else 0.35):
            found.append(building)
    return found


def access_house(station: dict, platforms: list, entrances: list, index, clearance) -> Polygon | None:
    spots = [e for e in entrances if numpy.linalg.norm(e - station["point"]) < 150]
    if spots:
        anchor = min(spots, key=lambda e: numpy.linalg.norm(e - station["point"]))
    elif platforms:
        anchor = numpy.array(max(platforms, key=lambda p: p.area).representative_point().coords[0])
    else:
        return None
    near = index.nearest(anchor)
    track = index.owner[near].line
    at = track.project(Point(anchor))
    heading = numpy.subtract(track.interpolate(at + 3).coords[0], track.interpolate(max(at - 3, 0)).coords[0])
    heading = heading / (numpy.linalg.norm(heading) or 1.0)
    normal = numpy.array([-heading[1], heading[0]])
    if numpy.dot(anchor - index.points[near], normal) < 0:
        normal = -normal
    for push in range(0, 30, 3):
        centre = anchor + normal * push
        house = Polygon([centre - heading * 6 - normal * 3.5, centre + heading * 6 - normal * 3.5,
                         centre + heading * 6 + normal * 3.5, centre - heading * 6 + normal * 3.5])
        if not house.intersects(clearance) and not any(house.intersects(p) for p in platforms):
            return house
    return None


def window(point, size: float) -> Polygon:
    return box(point[0] - size, point[1] - size, point[0] + size, point[1] + size)
