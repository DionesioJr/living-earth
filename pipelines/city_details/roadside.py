import csv
import json
import math

from objects import number
from shapely.geometry import Point
from street_index import StreetIndex, beside, frame_at, heading_to, signed_offset

SIGN_FROM_KERB_M = 0.35
NEAREST_STREET_M = 25.0
SLIDES_M = (0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 13.0)
NEAR_OBJECT_M = 1.5
PUSHES = 4
ON_AXIS_M = 0.5
WIDEST_WALK_M = 20.0
WALK_STRIP_M = 0.8
FURTHER_M = (0.35, 1.5, 3.0, 4.5)
PLACED_AS_SOURCE = {"bollard"}
OSM_AMENITIES = {"waste_basket": "waste_bin", "recycling": "recycling_bin", "post_box": "post_box"}
RECYCLING_DROP = "PEV"


def nearest_road(point: tuple, index: StreetIndex):
    found = [(distance - street.half, number_, street)
             for number_, (street, distance) in enumerate(index.near(point, NEAREST_STREET_M)) if street.drivable]
    return min(found)[2] if found else None


def facing_street(point: tuple, index: StreetIndex) -> float:
    street = nearest_road(point, index)
    if street is None:
        return 0.0
    spot = street.line.interpolate(street.line.project(Point(point)))
    return heading_to(point, (spot.x, spot.y))


def at_right_kerb(point: tuple, tags: dict, index: StreetIndex, buildings):
    street = nearest_road(point, index)
    if street is None:
        return None
    declared = tags.get("direction") or tags.get("traffic_signals:direction") or tags.get("traffic_sign:direction")
    travel = -1.0 if declared == "backward" and not street.oneway else 1.0
    along = street.line.project(Point(point))
    for slide in SLIDES_M:
        for sign in (-1.0, 1.0):
            spot = min(max(along - travel * slide, 0.0), street.line.length)
            side = travel * sign
            place = beside(street.line, spot, side * (street.half + SIGN_FROM_KERB_M))
            if not index.in_carriageway(place, 0.1) and not buildings.contains(place):
                _, (east, north) = frame_at(street.line, spot)
                return place, heading_to((0.0, 0.0), (-east * travel, -north * travel))
    return None


def off_the_road(point: tuple, index: StreetIndex, buildings):
    place = point
    for _ in range(PUSHES):
        deepest = max(((street.half - distance, number_, street)
                       for number_, (street, distance) in enumerate(index.near(place, NEAREST_STREET_M))
                       if street.drivable), default=(-1.0, 0, None))
        if deepest[0] < 0:
            break
        street = deepest[2]
        along, offset = signed_offset(street.line, place)
        side = -1.0 if abs(offset) < ON_AXIS_M else math.copysign(1.0, offset)
        place = beside(street.line, along, side * (street.half + SIGN_FROM_KERB_M))
    if index.in_carriageway(place):
        place = beyond_the_kerb(place, index, buildings)
    if place is not None:
        place = to_walk_edge(place, index)
    if place is None or buildings.contains(place):
        return None
    return place


def to_walk_edge(point: tuple, index: StreetIndex) -> tuple:
    for street, distance in index.near(point, WIDEST_WALK_M):
        if street.kind == "pedestrian" and distance < street.half - WALK_STRIP_M:
            along, offset = signed_offset(street.line, point)
            return beside(street.line, along, math.copysign(street.half - SIGN_FROM_KERB_M, offset))
    return point


def beyond_the_kerb(point: tuple, index: StreetIndex, buildings) -> tuple | None:
    street = nearest_road(point, index)
    along, offset = signed_offset(street.line, point)
    first = -1.0 if abs(offset) < ON_AXIS_M else math.copysign(1.0, offset)
    for side in (first, -first):
        for extra in FURTHER_M:
            place = beside(street.line, along, side * (street.half + extra))
            if not index.in_carriageway(place) and not buildings.contains(place):
                return place
    return None


def sign_kind(tags: dict) -> str | None:
    highway = tags.get("highway")
    if highway == "traffic_signals":
        return "signal"
    if highway == "stop":
        return "stop_sign"
    if highway == "give_way":
        return "give_way_sign"
    if "traffic_sign" in tags:
        return "speed_sign" if "maxspeed" in tags["traffic_sign"] else "road_sign"
    return None


def point_kind(tags: dict) -> str | None:
    if tags.get("amenity") in OSM_AMENITIES:
        return OSM_AMENITIES[tags["amenity"]]
    if tags.get("barrier") == "bollard":
        return "bollard"
    if tags.get("emergency") == "fire_hydrant":
        return "hydrant"
    if tags.get("highway") == "bus_stop":
        return "bus_stop"
    return None


def coordinates(element: dict, projection) -> tuple:
    spot = element if element["type"] == "node" else element["center"]
    return projection.metres(spot["lon"], spot["lat"])


def table(path, projection):
    with path.open(encoding="utf-8-sig", newline="") as content:
        for row in csv.DictReader(content, delimiter=";"):
            try:
                yield projection.metres(number(row["longitude"]), number(row["latitude"])), row
            except ValueError:
                continue


def listed_points(source, projection):
    for point, row in table(source / "recycling_points.csv", projection):
        if row["observacao"].strip() == RECYCLING_DROP:
            yield "recycling_bin", point, {}
    for point, _ in table(source / "traffic_cameras.csv", projection):
        yield "speed_camera", point, {}
    for feature in json.loads((source / "bike_racks.geojson").read_text(encoding="utf-8"))["features"]:
        if feature["geometry"] and feature["geometry"]["type"] == "Point":
            yield "bike_rack", projection.metres(*feature["geometry"]["coordinates"][:2]), {}


def placed(kind: str, point: tuple, tags: dict, index: StreetIndex, buildings) -> dict | None:
    if kind in ("signal", "stop_sign", "give_way_sign", "speed_sign", "road_sign"):
        found = at_right_kerb(point, tags, index, buildings)
        return found and {"kind": kind, "point": found[0], "heading": found[1]}
    place = point if kind in PLACED_AS_SOURCE else off_the_road(point, index, buildings)
    if place is None:
        return None
    heading = facing_street(place, index)
    if kind == "bike_rack":
        heading = round((heading + 90) % 360, 1)
    item = {"kind": kind, "point": place, "heading": heading}
    if kind == "bus_stop" and tags.get("shelter") == "yes":
        item["shelter"] = True
    return item


def roadside_objects(elements: list, source, projection, frame, index: StreetIndex, buildings, result) -> list:
    found = []
    for element in elements:
        tags = element.get("tags", {})
        kind = sign_kind(tags) or point_kind(tags)
        if kind:
            found.append((kind, coordinates(element, projection), tags))
    found += listed_points(source, projection)
    objects = []
    for kind, point, tags in found:
        if not frame.contains(Point(point)):
            continue
        item = placed(kind, point, tags, index, buildings)
        if item is None:
            result[f"dropped_{kind}"] += 1
        elif any(other["kind"] == kind and math.dist(other["point"], item["point"]) < NEAR_OBJECT_M
                 for other in objects):
            result[f"doubled_{kind}"] += 1
        else:
            objects.append(item)
    return objects
