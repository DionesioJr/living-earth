import json
import math
import zlib
from pathlib import Path

RISE_PER_WIDTH = 0.24
HIGHEST_RISE_M = 3.0
BUILDINGS_LEVEL = 14
HALLS = {"recife:686719": {"front_bearing": 199.0, "longitude": -34.87063, "latitude": -8.06212}}
PORT_HALLS = [{"parts": ("recife:686411", "recife:686412"), "front_bearing": 28.0,
               "longitude": -34.87143, "latitude": -8.06398, "eaves_m": 8.0, "rise_m": 3.6}]


def footprint(buildings: Path, identifier: str, longitude: float, latitude: float):
    degrees = 180 / 2**BUILDINGS_LEVEL
    column, row = int((longitude + 180) / degrees), int((90 - latitude) / degrees)
    for x in range(column - 1, column + 2):
        for y in range(row - 1, row + 2):
            path = buildings / str(x) / f"{y}.bin"
            if not path.exists():
                continue
            for building in json.loads(zlib.decompress(path.read_bytes()))["buildings"]:
                if building["id"] == identifier:
                    return building
    raise SystemExit(f"prédio {identifier} não encontrado em {buildings}")


def turn(first: float, second: float) -> float:
    return abs((first - second + 180) % 360 - 180)


def corners_of(ring: list, front_bearing: float, projection) -> list:
    points = [projection.metres(*point) for point in ring[:-1]]
    signed = sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(points, points[1:] + points[:1]))
    if signed < 0:
        points.reverse()
    edges = [(a, b) for a, b in zip(points, points[1:] + points[:1])]
    facing = [(a, b) for a, b in edges
              if turn(math.degrees(math.atan2(b[1] - a[1], a[0] - b[0])), front_bearing) < 30]
    left, right = max(facing, key=lambda edge: math.dist(*edge))
    width = math.dist(left, right)
    along = ((right[0] - left[0]) / width, (right[1] - left[1]) / width)
    inward = (-along[1], along[0])
    depth = max((x - left[0]) * inward[0] + (y - left[1]) * inward[1] for x, y in points)
    back = [(end[0] + inward[0] * depth, end[1] + inward[1] * depth) for end in (right, left)]
    return [left, right, *back]


TOWERS = [{"centre": (-124.0, 8.0), "rim": (-113.1, 8.0), "core": ((-131.0, -7.95), (-122.0, -5.2)),
           "origin": (-34.8705, -8.0635), "eaves_m": 33.9}]
METRES_PER_DEGREE_EAST, METRES_PER_DEGREE_NORTH = 110_250.0, 110_570.0


def towers_of() -> list:
    found = []
    for tower in TOWERS:
        longitude, latitude = tower["origin"]
        spots = [tower["centre"], tower["rim"], *tower["core"]]
        corners = [[round(longitude + x / METRES_PER_DEGREE_EAST, 7), round(latitude + y / METRES_PER_DEGREE_NORTH, 7)]
                   for x, y in spots]
        found.append({"style": "tower", "corners": corners, "eaves_m": tower["eaves_m"], "rise_m": 0.0})
    return found


def rectangle_of(points: list, front_bearing: float) -> list:
    out = (math.sin(math.radians(front_bearing)), math.cos(math.radians(front_bearing)))
    along = (-out[1], out[0])
    across = [x * along[0] + y * along[1] for x, y in points]
    ahead = [x * out[0] + y * out[1] for x, y in points]

    def corner(side: float, depth: float) -> tuple:
        return along[0] * side + out[0] * depth, along[1] * side + out[1] * depth

    return [corner(min(across), max(ahead)), corner(max(across), max(ahead)),
            corner(max(across), min(ahead)), corner(min(across), min(ahead))]


def port_halls_of(buildings: Path, projection) -> list:
    found = []
    for hall in PORT_HALLS:
        points = [projection.metres(*point) for part in hall["parts"]
                  for point in footprint(buildings, part, hall["longitude"], hall["latitude"])["rings"][0]]
        corners = rectangle_of(points, hall["front_bearing"])
        found.append({"style": "port", "corners": [projection.degrees(corner) for corner in corners],
                      "eaves_m": hall["eaves_m"], "rise_m": hall["rise_m"]})
    return found


def halls_of(buildings: Path, projection) -> list:
    found = port_halls_of(buildings, projection) + towers_of()
    for identifier, hall in HALLS.items():
        building = footprint(buildings, identifier, hall["longitude"], hall["latitude"])
        corners = corners_of(building["rings"][0], hall["front_bearing"], projection)
        width = math.dist(corners[0], corners[1])
        found.append({"corners": [projection.degrees(corner) for corner in corners],
                      "eaves_m": building.get("height") or building["estimated_height"],
                      "rise_m": round(min(width * RISE_PER_WIDTH, HIGHEST_RISE_M), 2)})
    return found
