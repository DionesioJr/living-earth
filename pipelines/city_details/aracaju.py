# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import argparse
import json
import math
import os
import zlib
from collections import Counter
from pathlib import Path

from shapely.geometry import LineString, Point, Polygon, box
from shapely.ops import unary_union
from shapely.prepared import prep
from shapely.validation import make_valid

DATA = Path(os.environ.get("EARTH_DATA") or Path(__file__).resolve().parents[2] / "data")
REGION = "aracaju"
LEVEL_DEGREES = 180 / 2**14
ORIGIN = (-37.05, -10.91)
EAST_M, NORTH_M = 111_195 * math.cos(math.radians(ORIGIN[1])), 111_195
OLIMPIO, FAUSTO = 82646468, 82646471
PIER_WAY = 379451259
PALACE = "57e20fb1-6c66-4128-8de5-4f7f8a16a3fa"
ARCHES_AT = (-37.0482133, -10.9888804)
ARCHES_BEARING = 305.0
WALK_M = 3.0
CROWN_CLEARANCE_M = 2.0
BAND_M = 0.55
KERB_PIECE_M = 4.0
STREET_WIDTH_M = 7.0
NOTE = (
    "pisos, gramados e canteiros das praças Olímpio Campos e Fausto Cardoso, calçada do Palácio Olímpio Campos, "
    "piso e tanques dos Arcos da Orla e Ponte do Imperador: desenhados a partir de fotos do Wikimedia Commons "
    "(Paul R. Burley, CC BY-SA 4.0; Tito Garcez, domínio público; Paulo JC Nogueira, CC BY-SA 3.0); medidas estimadas"
)


def metres(point) -> tuple[float, float]:
    return (point[0] - ORIGIN[0]) * EAST_M, (point[1] - ORIGIN[1]) * NORTH_M


def degrees(point) -> list[float]:
    return [round(point[0] / EAST_M + ORIGIN[0], 7), round(point[1] / NORTH_M + ORIGIN[1], 7)]


def read(path: Path) -> dict:
    return json.loads(zlib.decompress(path.read_bytes()))


def write(path: Path, content: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(zlib.compress(json.dumps(content, ensure_ascii=False, separators=(",", ":")).encode(), 9))


def polygons_of(shape):
    if shape.geom_type == "Polygon":
        if not shape.is_empty:
            yield shape
    elif hasattr(shape, "geoms"):
        for item in shape.geoms:
            yield from polygons_of(item)


def way_of(elements: list, identifier: int) -> Polygon:
    found = next(item for item in elements if item["id"] == identifier and item["type"] == "way")
    return make_valid(Polygon([metres((p["lon"], p["lat"])) for p in found["geometry"]]))


def buildings_around() -> tuple:
    shapes, palace = [], None
    for path in (DATA / "regions" / REGION / "buildings").glob("*/*.bin"):
        for building in read(path)["buildings"]:
            ring = [metres(point) for point in building["rings"][0]]
            if abs(ring[0][0]) > 900 or abs(ring[0][1]) > 900 or str(building["id"]).startswith("aju:"):
                continue
            shape = make_valid(Polygon(ring))
            shapes.append(shape)
            if building["id"] == PALACE:
                palace = shape
    return unary_union(shapes), palace


def roads_around(window) -> tuple:
    beds, walks = [], []
    for path in (DATA / "regions" / REGION / "streets").glob("*/*.bin"):
        for street in read(path)["streets"]:
            line = LineString([metres(point) for point in street["points"]])
            if not line.intersects(window):
                continue
            if street.get("kind", street.get("highway")) in ("footway", "path", "steps", "pedestrian"):
                walks.append(line.buffer(WALK_M / 2))
            else:
                beds.append(line.buffer((street.get("width") or STREET_WIDTH_M) / 2))
    return unary_union(beds), unary_union(walks)


def mapped_walks(elements: list):
    lines = []
    for item in elements:
        tags = item.get("tags", {})
        if item["type"] == "way" and tags.get("highway") in ("footway", "path", "pedestrian", "steps"):
            points = [metres((p["lon"], p["lat"])) for p in item.get("geometry", [])]
            if len(points) > 1:
                lines.append(LineString(points))
    return lines


def turned(at, ahead: float, across: float) -> tuple[float, float]:
    angle = math.radians(ARCHES_BEARING)
    out = math.sin(angle), math.cos(angle)
    return at[0] + out[0] * ahead - out[1] * across, at[1] + out[1] * ahead + out[0] * across


def squares_floors(elements: list, built, palace, roads) -> tuple[list, list]:
    floors, kerbs = [], []
    lines = mapped_walks(elements)
    for identifier, paving, order in ((OLIMPIO, "sett", 7), (FAUSTO, "walk_concrete", 7)):
        square = way_of(elements, identifier).difference(built).difference(roads)
        inside = [line for line in lines if line.intersects(square)]
        border = square.difference(square.buffer(-WALK_M))
        walks = unary_union([line.buffer(WALK_M) for line in inside] + [border]).intersection(square)
        green = square.difference(walks)
        floors += [(paving, order, walks), ("lawn", 1, green)]
        kerbs.append(green.buffer(-0.05).boundary)
        if identifier == FAUSTO:
            bands = unary_union([line.buffer(BAND_M / 2, cap_style="flat") for line in inside])
            edge = walks.difference(walks.buffer(-BAND_M))
            floors.append(("paver", order + 1, unary_union([bands.intersection(walks), edge])))
    if palace is not None:
        front = palace.buffer(9.0, join_style="mitre").difference(palace.buffer(0.2)).difference(roads)
        floors.append(("portuguese_scrolls", 9, front))
    return floors, kerbs


def arches_floors() -> list:
    at = metres(ARCHES_AT)
    ground = Polygon([turned(at, a, b) for a, b in ((-9, -16), (14, -16), (14, 16), (-9, 16))])
    pools = [Point(turned(at, ahead, across)).buffer(radius, 16) for ahead, across, radius in (
        (6.0, 0.0, 2.0), (4.5, -4.5, 1.2), (4.5, 4.5, 1.2), (9.0, -2.8, 1.2), (9.0, 2.8, 1.2),
        (3.0, -9.0, 1.4), (3.0, 9.0, 1.4))]
    rims = unary_union([pool.buffer(0.25) for pool in pools])
    water = unary_union(pools)
    return [("portuguese_plain", 8, ground.difference(rims)), ("square_border", 8, rims.difference(water)),
            ("water", 8, water)]


def pier_parts(elements: list) -> tuple[list, list]:
    pier = way_of(elements, PIER_WAY)
    edge = [line for line in (pier.exterior.difference(box(*pier.bounds[:2], pier.bounds[0] + 4, pier.bounds[3])),)]
    return [("walk_concrete", 9, pier)], edge


def pieces(line):
    for part in getattr(line, "geoms", [line]):
        length = part.length
        count = max(1, math.ceil(length / KERB_PIECE_M))
        spots = [part.interpolate(length * step / count) for step in range(count + 1)]
        if length > 0.5:
            yield from zip(spots, spots[1:])


def tile_of(point: list) -> tuple[int, int]:
    return int((point[0] + 180) // LEVEL_DEGREES), int((90 - point[1]) // LEVEL_DEGREES)


def tile_box(tile: tuple[int, int]):
    west, north = tile[0] * LEVEL_DEGREES - 180, 90 - tile[1] * LEVEL_DEGREES
    return box(*metres((west, north - LEVEL_DEGREES)), *metres((west + LEVEL_DEGREES, north)))


def tiles_of(shape):
    west, south, east, north = shape.bounds
    first, last = tile_of(degrees((west, north))), tile_of(degrees((east, south)))
    for x in range(first[0], last[0] + 1):
        for y in range(first[1], last[1] + 1):
            yield x, y


def clear_canopy(walks) -> int:
    cells, size = 256, LEVEL_DEGREES / 256
    cleared = 0
    reach = prep(walks.buffer(CROWN_CLEARANCE_M))
    for tile in tiles_of(walks):
        path = DATA / "regions" / REGION / "vegetation" / str(tile[0]) / f"{tile[1]}.bin"
        if not path.exists():
            continue
        planes = bytearray(zlib.decompress(path.read_bytes()))
        west, north = tile[0] * LEVEL_DEGREES - 180, 90 - tile[1] * LEVEL_DEGREES
        for row in range(cells):
            for column in range(cells):
                index = row * cells + column
                if planes[index] and reach.contains(
                        Point(metres((west + (column + 0.5) * size, north - (row + 0.5) * size)))):
                    for plane in range(3):
                        planes[plane * cells * cells + index] = 0
                    cleared += 1
        path.write_bytes(zlib.compress(bytes(planes), 9))
    return cleared


def main() -> None:
    argparse.ArgumentParser(description="Praças, Ponte do Imperador e Arcos da Orla de Aracaju.").parse_args()
    output = DATA / "regions" / REGION / "city_details"
    elements = json.loads((DATA / "source/city_details" / REGION / "osm.json").read_text(encoding="utf-8"))["elements"]
    elements += json.loads(
        (DATA / "source/city_details" / REGION / "osm_squares.json").read_text(encoding="utf-8"))["elements"]
    built, palace = buildings_around()
    window = box(-600, -600, 500, 200)
    roads, _ = roads_around(window)
    floors, kerbs = squares_floors(elements, built, palace, roads)
    deck, rails = pier_parts(elements)
    walks = unary_union([area for kind, _, area in floors if kind in ("sett", "walk_concrete")])
    floors += deck + arches_floors()
    cleared = clear_canopy(walks)
    edges = [("kerb", line) for line in kerbs] + [("quay_rail", line) for line in rails]
    counts = Counter()
    contents: dict = {}
    empty = ("floors", "quays", "roses", "bridges", "objects", "edges", "crossings", "wires", "halls")

    def content_of(tile):
        if tile not in contents:
            path = output / str(tile[0]) / f"{tile[1]}.bin"
            contents[tile] = read(path) if path.exists() else {name: [] for name in empty}
        return contents[tile]

    for kind, order, area in floors:
        for tile in tiles_of(area):
            for polygon in polygons_of(make_valid(area.intersection(tile_box(tile))).simplify(0.15)):
                if polygon.area < 0.5:
                    continue
                rings = [[degrees(p) for p in ring.coords] for ring in (polygon.exterior, *polygon.interiors)]
                entry = {"kind": kind, "order": order, "rings": rings}
                if entry not in content_of(tile)["floors"]:
                    content_of(tile)["floors"].append(entry)
                    counts[kind] += 1
    for kind, line in edges:
        for first, second in pieces(line.simplify(0.2)):
            ends = [degrees((first.x, first.y)), degrees((second.x, second.y))]
            entry = {"kind": kind, "line": ends}
            if entry not in content_of(tile_of(ends[0]))["edges"]:
                content_of(tile_of(ends[0]))["edges"].append(entry)
                counts[kind] += 1
    for tile, content in contents.items():
        write(output / str(tile[0]) / f"{tile[1]}.bin", content)
    path = output / "metadata.json"
    metadata = json.loads(path.read_text(encoding="utf-8"))
    metadata["illustrative"] = [item for item in metadata.get("illustrative", []) if item != NOTE] + [NOTE]
    path.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{REGION}: {dict(counts)}, {cleared} células de copa sobre os passeios retiradas")


if __name__ == "__main__":
    main()
