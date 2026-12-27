# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import argparse
import json
import math
import zlib
from pathlib import Path

from build import tile_of
from geometry import Projection
from shapely.geometry import LineString, Point, Polygon
from shapely.ops import unary_union

BOUNDS = (-34.8556, -7.8490, -34.8510, -7.8420)
TILES = ((13211, 8905), (13211, 8906))
SETT_WAYS = {712078620, 244474948}
SIDEWALK_WAYS = {712078620}
CONCRETE_WAYS = {
    244474951, 244474953, 244474954, 244474956, 244474958, 244474959, 244474961, 244474963, 244474965,
    244474967, 244474968, 244474970, 244474972, 1023293344, 1023293345, 1023293346, 1023293349, 1023293350,
}
POLE_SPACING_M = 28.0
POLE_SETBACK_M = 0.45
SETT_WIDTH_M = 5.0
CONCRETE_WIDTH_M = 4.0
SERVICE_WIDTH_M = 3.0
SECTIONS = ("floors", "quays", "roses", "bridges", "objects", "edges", "crossings", "wires", "halls")
WALL_OFFSET_M = 1.4
WALL_PIECE_M = 3.0
EAST, WEST = 1, -1
WALLS = (
    (712078620, EAST, -7.84462, -7.84395),
    (712078620, WEST, -7.84492, -7.84455),
    (244474970, EAST, -7.84495, -7.84485),
    (244474970, WEST, -7.84495, -7.84485),
)
NOTE = (
    " Nova Cruz II (Igarassu): piso das ruas, postes, fios e muros ilustrativos, descritos por escrito a partir de"
    " observação do lugar; traçado do OpenStreetMap."
)
ILLUSTRATIVE = "postes, fios, muros e piso das ruas de Nova Cruz II"


def read(path: Path) -> dict:
    return json.loads(zlib.decompress(path.read_bytes()))


def write(path: Path, content: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(zlib.compress(json.dumps(content, ensure_ascii=False, separators=(",", ":")).encode(), 9))


def is_local(street: dict) -> bool:
    west, south, east, north = BOUNDS
    return all(west <= lon <= east and south <= lat <= north for lon, lat in street["points"])


def pave(street: dict) -> None:
    if not is_local(street) or street["id"] not in SETT_WAYS | CONCRETE_WAYS:
        return
    marks = street.setdefault("marks", {})
    marks.pop("surface_estimated", None)
    marks.pop("outskirts", None)
    marks.pop("paint_from_m", None)
    marks["smoothness"] = "excellent"
    if street["id"] in SETT_WAYS:
        marks["surface"] = "sett"
        if street["id"] in SIDEWALK_WAYS:
            marks["sidewalk"] = "both"
        street["width"] = SETT_WIDTH_M
    else:
        marks["surface"] = "concrete"
        street["width"] = CONCRETE_WIDTH_M


def width_of(street: dict) -> float:
    return street["width"] or SERVICE_WIDTH_M


def poles_along(streets: list, buildings, roads, projection: Projection) -> tuple[list, list]:
    poles, wires, taken = [], [], []
    for street in sorted(streets, key=lambda item: (item["id"] not in SETT_WAYS, item["id"], item["points"][0])):
        line = LineString([projection.metres(*point) for point in street["points"]])
        if line.length < POLE_SPACING_M / 2:
            continue
        count = max(1, round(line.length / POLE_SPACING_M))
        previous = None
        for step in range(count + 1):
            along = line.length * step / count
            near, ahead = line.interpolate(max(along - 1.0, 0.0)), line.interpolate(min(along + 1.0, line.length))
            dx, dy = ahead.x - near.x, ahead.y - near.y
            size = math.hypot(dx, dy) or 1.0
            spot = line.interpolate(along)
            offset = width_of(street) / 2 + POLE_SETBACK_M
            point = (spot.x - dy / size * offset, spot.y + dx / size * offset)
            if buildings.intersects(Point(point).buffer(0.25)) or roads.contains(Point(point)):
                previous = None
                continue
            close = [other for other in taken if math.dist(other, point) < 9.0]
            if close:
                previous = close[0]
                continue
            taken.append(point)
            heading = round(math.degrees(math.atan2(spot.x - point[0], spot.y - point[1])) % 360, 1)
            poles.append({"kind": "utility_pole", "point": projection.degrees(point), "heading": heading})
            if len(poles) % 2:
                poles.append({"kind": "arm", "point": projection.degrees(point), "heading": heading})
            if previous and 7.0 <= math.dist(previous, point) <= 45.0:
                wires.append([previous, point])
            previous = point
    spans = [[projection.degrees(end) for end in span] for span in wires
             if not buildings.intersects(LineString(span).interpolate(0.5, normalized=True).buffer(0.1))]
    return poles, spans


def walls_along(streets: list, buildings, roads, projection: Projection) -> list:
    edges = []
    for way, side, south, north in WALLS:
        for street in (item for item in streets if item["id"] == way):
            line = LineString([projection.metres(*point) for point in street["points"]])
            offset = width_of(street) / 2 + WALL_OFFSET_M
            count = max(1, round(line.length / WALL_PIECE_M))
            spots = []
            for step in range(count + 1):
                along = line.length * step / count
                near, ahead = line.interpolate(max(along - 1.0, 0.0)), line.interpolate(min(along + 1.0, line.length))
                dx, dy = ahead.x - near.x, ahead.y - near.y
                size = math.hypot(dx, dy) or 1.0
                left = (-dy / size, dx / size)
                sign = 1 if left[0] * side > 0 or abs(left[0]) < 0.3 and left[1] * side > 0 else -1
                spot = line.interpolate(along)
                spots.append((spot.x + left[0] * sign * offset, spot.y + left[1] * sign * offset))
            for first, second in zip(spots, spots[1:]):
                ends = [projection.degrees(first), projection.degrees(second)]
                piece = LineString([first, second])
                latitude = (ends[0][1] + ends[1][1]) / 2
                if south <= latitude <= north and not buildings.intersects(piece) and not roads.intersects(piece):
                    edges.append({"kind": "wall", "line": ends})
    return edges


def describe(source: Path, output: Path) -> None:
    metadata = json.loads((source / "metadata.json").read_text(encoding="utf-8"))
    west, south, east, north = metadata["bounds"]
    metadata["bounds"] = [west, south, max(east, BOUNDS[2]), max(north, BOUNDS[3])]
    metadata["attribution"] = metadata["attribution"].replace(NOTE, "") + NOTE
    kept = [item for item in metadata.get("illustrative", []) if item != ILLUSTRATIVE]
    metadata["illustrative"] = kept + [ILLUSTRATIVE]
    (output / "metadata.json").write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description="Ruas, postes e fios de Nova Cruz II, em Igarassu.")
    parser.add_argument("--streets", type=Path, required=True, help="pasta streets pronta da região")
    parser.add_argument("--buildings", type=Path, required=True, help="pasta buildings pronta da região")
    parser.add_argument("--details", type=Path, required=True, help="pasta city_details pronta da região")
    parser.add_argument("--to", dest="output", type=Path, required=True, help="pasta nova da região")
    options = parser.parse_args()
    projection = Projection(BOUNDS)
    streets, footprints = [], []
    for x, y in TILES:
        content = read(options.streets / str(x) / f"{y}.bin")
        for street in content["streets"]:
            pave(street)
        write(options.output / "streets" / str(x) / f"{y}.bin", content)
        streets += [street for street in content["streets"]
                    if street["id"] in SETT_WAYS | CONCRETE_WAYS and is_local(street)]
        for building in read(options.buildings / str(x) / f"{y}.bin")["buildings"]:
            ring = [projection.metres(*point) for point in building["rings"][0]]
            footprints.append(Polygon(ring))
    roads = unary_union([LineString([projection.metres(*point) for point in street["points"]])
                         .buffer(width_of(street) / 2) for street in streets])
    buildings = unary_union(footprints)
    poles, wires = poles_along(streets, buildings, roads, projection)
    walls = walls_along(streets, buildings, roads, projection)
    for tile in TILES:
        x, y = tile
        existing = options.details / str(x) / f"{y}.bin"
        content = read(existing) if existing.exists() else {section: [] for section in SECTIONS}
        added = {
            "objects": [item for item in poles if tile_of(item["point"]) == tile],
            "wires": [span for span in wires if tile_of(span[0]) == tile],
            "edges": [edge for edge in walls if tile_of(edge["line"][0]) == tile],
        }
        for section, items in added.items():
            content[section] += [item for item in items if item not in content[section]]
        write(options.output / "city_details" / str(x) / f"{y}.bin", content)
    describe(options.details, options.output / "city_details")
    print(f"Nova Cruz II: {len(streets)} trechos de rua, {len(poles)} postes e braços, {len(wires)} vãos de fio, {len(walls)} trechos de muro")


if __name__ == "__main__":
    main()
