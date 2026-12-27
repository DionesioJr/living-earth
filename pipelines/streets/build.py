# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely==2.1.2"]
# ///
import argparse
import json
import math
import zlib
from collections import defaultdict
from itertools import pairwise
from pathlib import Path

from geography import Point, distance
from openstreetmap import read_features, read_timestamp
from refine import refine
from regions import INLAND, REGIONS, output_path, source_path
from surfaces import ESTIMATE_RULE, INLAND_NOTE, estimate_surfaces, mark_outskirts, pave_inland_towns

LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL
DECIMALS = 7
PLACE_PRIORITY = (
    "city",
    "town",
    "village",
    "suburb",
    "quarter",
    "neighbourhood",
    "hamlet",
    "aerodrome",
    "beach",
    "peak",
)
DUPLICATE_PLACE_METRES = 2_000.0
EQUATORIAL_RADIUS = 6_378_137.0
ECCENTRICITY_SQUARED = 0.00669437999014
MARKING_DEFAULTS = {
    "manual": "CONTRAN, Manual Brasileiro de Sinalização de Trânsito, volume IV",
    "line_width_m": {"urban": 0.10, "motorway_and_trunk": 0.15},
    "dash_and_gap_m": {"urban": [2, 4], "motorway_and_trunk": [3, 9]},
    "arrow_length_m": {"urban": 5.0, "motorway_and_trunk": 7.5},
    "arrow_spacing_m": {"urban": 30, "motorway_and_trunk": 50},
    "narrowest_lane_m": 2.7,
    "sidewalk_width_m": {"value": 1.2, "source": "ABNT NBR 9050, faixa livre mínima"},
}

Tile = tuple[int, int]
Bounds = tuple[float, float, float, float]


def tile_of(longitude: float, latitude: float) -> Tile:
    return math.floor((longitude + 180) / TILE_DEGREES), math.floor((90 - latitude) / TILE_DEGREES)


def is_inside(point: Point, bounds: Bounds) -> bool:
    west, south, east, north = bounds
    return west <= point[0] <= east and south <= point[1] <= north


def border_fractions(start: float, end: float, limits: tuple[float, float]) -> list[float]:
    low, high = min(start, end), max(start, end)
    lines = [k * TILE_DEGREES for k in range(math.floor(low / TILE_DEGREES) + 1, math.ceil(high / TILE_DEGREES))]
    lines += [limit for limit in limits if low < limit < high]
    return [(line - start) / (end - start) for line in lines]


def split_segment(start: Point, end: Point, bounds: Bounds) -> list[tuple[Point, Point, Tile | None]]:
    tile = tile_of(*start)
    if tile == tile_of(*end) and is_inside(start, bounds) and is_inside(end, bounds):
        return [(start, end, tile)]
    west, south, east, north = bounds
    crossings = border_fractions(start[0], end[0], (west, east)) + border_fractions(start[1], end[1], (south, north))
    fractions = [0.0, *sorted(crossings), 1.0]

    def at(fraction: float) -> Point:
        return start[0] + (end[0] - start[0]) * fraction, start[1] + (end[1] - start[1]) * fraction

    def vertex(fraction: float) -> Point:
        if fraction in (0.0, 1.0):
            return end if fraction else start
        longitude, latitude = at(fraction)
        return round(longitude, DECIMALS), round(latitude, DECIMALS)

    parts = []
    for first, last in pairwise(fractions):
        middle = at((first + last) / 2)
        parts.append((vertex(first), vertex(last), tile_of(*middle) if is_inside(middle, bounds) else None))
    return parts


def ground_metres(start: Point, end: Point) -> float:
    latitude = math.radians((start[1] + end[1]) / 2)
    shrink = 1 - ECCENTRICITY_SQUARED * math.sin(latitude) ** 2
    prime = EQUATORIAL_RADIUS / math.sqrt(shrink)
    meridian = prime * (1 - ECCENTRICITY_SQUARED) / shrink
    east = math.radians(end[0] - start[0]) * prime * math.cos(latitude)
    return math.hypot(east, math.radians(end[1] - start[1]) * meridian)


def clip(points: list[Point], bounds: Bounds) -> list[tuple[Tile, list[Point], float]]:
    pieces = []
    current = None
    walked = 0.0
    for start, end in pairwise(points):
        for first, last, tile in split_segment(start, end, bounds):
            if first == last:
                continue
            if tile is not None and tile == current:
                pieces[-1][1].append(last)
            elif tile is not None:
                pieces.append((tile, [first, last], walked))
            walked += ground_metres(first, last)
            current = tile
    return pieces


def write_atomically(path: Path, content: bytes) -> None:
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(content)
    temporary.replace(path)


def encode(feature: dict) -> str:
    return json.dumps(feature, ensure_ascii=False, separators=(",", ":"))


def remove_duplicate_places(places: list[dict]) -> list[dict]:
    kept = defaultdict(list)
    for place in sorted(places, key=lambda place: (PLACE_PRIORITY.index(place["kind"]), place["id"])):
        namesakes = kept[place["name"]]
        if all(distance(place["point"], other["point"]) >= DUPLICATE_PLACE_METRES for other in namesakes):
            namesakes.append(place)
    identities = {(place["kind"], place["id"]) for namesakes in kept.values() for place in namesakes}
    return [place for place in places if (place["kind"], place["id"]) in identities]


def read_source(source: Path, bounds: Bounds) -> tuple[list[dict], list[dict]]:
    streets, places = [], []
    for kind, feature in read_features(source):
        if kind == "streets":
            streets.append(feature)
        elif is_inside(feature["point"], bounds):
            places.append(feature)
    return streets, places


def collect_tiles(streets: list[dict], places: list[dict], bounds: Bounds) -> tuple[dict[Tile, dict[str, list[str]]], set[str]]:
    tiles = defaultdict(lambda: {"streets": [], "places": []})
    classes = set()
    for feature in streets:
        for tile, points, start in clip(feature["points"], bounds):
            marks = feature["marks"]
            if "paint_from_m" in marks:
                marks = marks | {"paint_from_m": round(feature.get("from_m", 0.0) + start, 2)}
            piece = {key: value for key, value in feature.items() if key not in ("marks", "from_m")} | {"points": points}
            tiles[tile]["streets"].append(encode(piece | ({"marks": marks} if marks else {})))
            classes.add(feature["class"])
    for place in remove_duplicate_places(places):
        tiles[tile_of(*place["point"])]["places"].append(encode(place))
    return tiles, classes


def publish_tiles(tiles: dict[Tile, dict[str, list[str]]], output: Path) -> int:
    size = 0
    for x in {x for x, _ in tiles}:
        (output / str(x)).mkdir(exist_ok=True)
    for (x, y), content in tiles.items():
        text = f'{{"streets":[{",".join(content["streets"])}],"places":[{",".join(content["places"])}]}}'
        compressed = zlib.compress(text.encode(), 9)
        write_atomically(output / str(x) / f"{y}.bin", compressed)
        size += len(compressed)
    return size


def remove_stale_tiles(tiles: dict[Tile, dict[str, list[str]]], output: Path) -> None:
    for path in output.glob("*/*.bin"):
        if (int(path.parent.name), int(path.stem)) not in tiles:
            path.unlink()


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera os blocos de ruas e lugares de uma região.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    bounds, source, output = REGIONS[region], source_path(region), output_path(region)

    streets, places = read_source(source, bounds)
    estimated_km = estimate_surfaces(streets, places)
    inland_km = pave_inland_towns(streets, places) if region in INLAND else 0.0
    mark_outskirts(streets, places)
    streets, refinement = refine(region, streets)
    tiles, classes = collect_tiles(streets, places, bounds)
    output.mkdir(parents=True, exist_ok=True)
    (output / "metadata.json").unlink(missing_ok=True)
    size = publish_tiles(tiles, output)
    remove_stale_tiles(tiles, output)
    metadata = {
        "source": "OpenStreetMap (Overpass API)",
        "attribution": "© colaboradores do OpenStreetMap",
        "license": "ODbL-1.0",
        "data_timestamp": read_timestamp(source),
        "level": LEVEL,
        "encoding": "zlib-json",
        "bounds": bounds,
        "classes": sorted(classes),
        "marking_defaults": MARKING_DEFAULTS,
        "surface_estimate": ESTIMATE_RULE | {"estimated_km": estimated_km}
        | ({"inland_cobblestone_km": inland_km, "inland_rule": INLAND_NOTE} if region in INLAND else {}),
        "refinement": refinement,
    }
    write_atomically(output / "metadata.json", (json.dumps(metadata, indent=2, ensure_ascii=False) + "\n").encode())
    print(f"{region}: {len(tiles)} blocos, {size / 1e6:.2f} MB, dados de {metadata['data_timestamp']}", flush=True)
    print(json.dumps(refinement), flush=True)


if __name__ == "__main__":
    main()
