# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely>=2.1"]
# ///
import argparse
import json
import math
import re
import shutil
import zlib
from collections import defaultdict

import numpy
import shapely
from shapely import LineString, Point, Polygon
from shapely.ops import unary_union

from markings import paint_runway, paint_taxiway
from sources import REGIONS, metres_per_degree, output_path, read_features, read_runway_sizes

LEVEL = 14
TERRAIN_NODE_DEGREES = 180 / 2**12 / 256
DECIMALS = 8
TAXIWAY_WIDTH_M = {"SBRF": 23.0}
OTHER_TAXIWAY_WIDTH_M = 15.0
OTHER_RUNWAY_WIDTH_M = 18.0
UNPAVED = ("unpaved", "dirt", "ground", "grass", "gravel", "earth", "sand")
RUNWAY_NAME = re.compile(r"(\d{2}[LCR]?)/(\d{2}[LCR]?)")


class Plane:
    def __init__(self, bounds: tuple[float, float, float, float]):
        west, south, east, north = bounds
        self.origin = numpy.array([(west + east) / 2, (south + north) / 2])
        self.scale = numpy.array(metres_per_degree(self.origin[1]))

    def to_metres(self, points: list[dict]) -> numpy.ndarray:
        return (numpy.array([(point["lon"], point["lat"]) for point in points]) - self.origin) * self.scale

    def to_degrees(self, shape: shapely.Geometry) -> shapely.Geometry:
        return shapely.transform(shape, lambda points: points / self.scale + self.origin)


def width_of(tags: dict[str, str]) -> float | None:
    match = re.fullmatch(r"(\d+(?:\.\d+)?)\s*m?", tags.get("width", ""))
    return float(match[1]) if match else None


def is_unpaved(tags: dict[str, str]) -> bool:
    return tags.get("surface") in UNPAVED


def find_airport(shape: shapely.Geometry, airports: list[tuple[str | None, Polygon]]) -> str | None:
    return next((code for code, area in airports if code and area.intersects(shape)), None)


def runway_ending_at(stopway: LineString, ways: list[tuple[dict[str, str], numpy.ndarray]]) -> dict[str, str]:
    return next(
        (
            tags
            for tags, points in ways
            if tags["aeroway"] == "runway" and stopway.distance(shapely.MultiPoint(points[[0, -1]])) < 1
        ),
        {},
    )


def read_shapes(region: str) -> tuple[dict[str, shapely.Geometry], list[dict], str]:
    elements, timestamp = read_features(region)
    plane, sizes = Plane(REGIONS[region]), read_runway_sizes()
    ways = [(element["tags"], plane.to_metres(element["geometry"])) for element in elements]
    airports = [
        (tags.get("icao"), Polygon(points)) for tags, points in ways if tags["aeroway"] == "aerodrome" and len(points) > 3
    ]
    groups, runways = defaultdict(list), []
    for tags, points in ways:
        kind = tags["aeroway"]
        if kind == "apron" and len(points) > 3:
            groups["apron"].append(shapely.make_valid(Polygon(points)))
        elif kind in ("taxiway", "taxilane"):
            line = LineString(points)
            width = width_of(tags) or TAXIWAY_WIDTH_M.get(find_airport(line, airports), OTHER_TAXIWAY_WIDTH_M)
            groups["unpaved" if is_unpaved(tags) else "taxiway"].append(line.buffer(width / 2))
            if not is_unpaved(tags):
                groups["yellow"].append(paint_taxiway(line))
        elif kind in ("runway", "stopway"):
            line = LineString(points)
            airport = find_airport(line, airports)
            if kind == "stopway":
                tags = runway_ending_at(line, ways) | tags
            name = RUNWAY_NAME.search(tags.get("ref", ""))
            registered = sizes.get((airport, name[0])) if name else None
            width = width_of(tags) or (registered[1] if registered else None)
            groups["unpaved" if is_unpaved(tags) else "runway"].append(
                line.buffer((width or OTHER_RUNWAY_WIDTH_M) / 2, cap_style="flat")
            )
            if kind == "runway":
                runways.append(
                    {
                        "airport": airport,
                        "name": name[0] if name else None,
                        "length_m": round(line.length, 1),
                        "width_m": round(width, 1) if width else None,
                        "registered_length_m": round(registered[0], 1) if registered else None,
                    }
                )
            if kind == "runway" and airport and name and width:
                groups["white"] += paint_runway(points[0], points[-1], width, list(name.groups()))
    merged = {kind: unary_union(shapes) for kind, shapes in groups.items()}
    empty = Polygon()
    runway, taxiway, apron, unpaved = (merged.get(kind, empty) for kind in ("runway", "taxiway", "apron", "unpaved"))
    merged["taxiway"] = taxiway - runway
    merged["apron"] = apron - runway - taxiway
    merged["unpaved"] = unpaved - runway - taxiway - apron
    merged["yellow"] = merged.get("yellow", empty) - runway
    return {kind: plane.to_degrees(shape) for kind, shape in merged.items() if not shape.is_empty}, runways, timestamp


def terrain_triangles(bounds: tuple[float, float, float, float]) -> numpy.ndarray:
    west, south, east, north = bounds
    step = TERRAIN_NODE_DEGREES
    columns = range(math.floor((west + 180) / step), math.ceil((east + 180) / step))
    rows = range(math.floor((90 - north) / step), math.ceil((90 - south) / step))
    triangles = []
    for column in columns:
        left, right = column * step - 180, (column + 1) * step - 180
        for row in rows:
            top, bottom = 90 - row * step, 90 - (row + 1) * step
            triangles.append(((left, top), (left, bottom), (right, top)))
            triangles.append(((right, bottom), (right, top), (left, bottom)))
    return numpy.array([Polygon(corners) for corners in triangles])


def drape(shape: shapely.Geometry) -> list[Polygon]:
    pieces = []
    for part in shapely.get_parts(shape):
        if part.geom_type != "Polygon":
            continue
        cells = terrain_triangles(part.bounds)
        shapely.prepare(part)
        touching = cells[shapely.intersects(part, cells)]
        for piece in shapely.get_parts(shapely.intersection(part, touching)):
            if piece.geom_type == "Polygon" and piece.area > 0:
                pieces += shapely.constrained_delaunay_triangles(piece).geoms
    return pieces


def tile_of(point: Point) -> tuple[int, int]:
    size = 180 / 2**LEVEL
    return math.floor((point.x + 180) / size), math.floor((90 - point.y) / size)


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera pistas, pistas de táxi e pátios de uma região.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    shapes, runways, timestamp = read_shapes(region)
    tiles = defaultdict(lambda: defaultdict(list))
    for kind, shape in shapes.items():
        for triangle in drape(shape):
            corners = numpy.round(shapely.get_coordinates(triangle)[:3], DECIMALS)
            tiles[tile_of(triangle.centroid)][kind] += corners.ravel().tolist()

    output = output_path(region)
    partial = output.with_name(output.name + ".partial")
    shutil.rmtree(partial, ignore_errors=True)
    partial.mkdir(parents=True)
    for (x, y), kinds in tiles.items():
        (partial / str(x)).mkdir(exist_ok=True)
        content = {"areas": [{"kind": kind, "triangles": corners} for kind, corners in kinds.items()]}
        (partial / str(x) / f"{y}.bin").write_bytes(zlib.compress(json.dumps(content, separators=(",", ":")).encode(), 9))
    metadata = {
        "source": "OpenStreetMap (Overpass API); largura das pistas também do cadastro OurAirports",
        "attribution": "© colaboradores do OpenStreetMap; OurAirports (domínio público)",
        "license": "ODbL-1.0",
        "data_timestamp": timestamp,
        "level": LEVEL,
        "encoding": "zlib-json",
        "bounds": REGIONS[region],
        "markings": "standard",
        "taxiway_width": "standard",
        "runways": runways,
    }
    (partial / "metadata.json").write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    shutil.rmtree(output, ignore_errors=True)
    partial.rename(output)
    count = sum(len(corners) // 6 for kinds in tiles.values() for corners in kinds.values())
    print(f"{region}: {len(tiles)} blocos, {count} triângulos, pistas {[run for run in runways if run['name']]}", flush=True)


if __name__ == "__main__":
    main()
