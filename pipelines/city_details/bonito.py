# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import argparse
import json
import math
import shutil
import zlib
from collections import Counter, defaultdict
from datetime import date
from itertools import pairwise
from pathlib import Path

from geometry import Projection, lines_of, polygons_of
from shapely.geometry import LineString, Point, Polygon, box
from shapely.ops import unary_union
from shapely.prepared import prep
from shapely.strtree import STRtree
from street_index import DRAW_ORDER, beside, heading_to, read_streets

BOUNDS = (-35.737, -8.478, -35.720, -8.464)
CENTRE = (-35.7290, -8.4720)
CENTRE_REACH_M = 650.0
LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL
COBBLED_KINDS = {"residential", "unclassified", "tertiary", "living_street", "road"}
SIDEWALK_M = 1.7
CLEAN_SETT_STREETS = {
    "Praça da Matriz", "Praça São Sebastião", "Praça Bandeira", "Rua Severino Miranda de Brito",
    "Rua Comendador João Germiniano Pereira", "Rua João Germiniano Pereira", "Rua Esdras Emiliando de Souza",
    "Rua Esmeraldino Bandeira", "Avenida Agamenon Magalhães", "Avenida Doutor Alberto de Oliveira",
}
KERB_PIECE_M = 6.0
SHORTEST_KERB_M = 1.0
POLE_SPACING_M = 30.0
POLE_FROM_KERB_M = 0.4
SHORTEST_STREET_FOR_POLES_M = 25.0
SAME_POLE_M = 12.0
LONGEST_SPAN_M = 45.0
LAMP_EVERY = 2
BENCH_SPACING_M = 13.0
SQUARE_REACH_M = 3.0
BENCH_INSET_M = 1.4
LAWN_INSET_M = 6.5
SMALLEST_AREA_M2 = 2.0
SAO_SEBASTIAO = [
    (-35.729685, -8.471459), (-35.729455, -8.471298), (-35.729416, -8.471315), (-35.728932, -8.472260),
    (-35.728942, -8.472295), (-35.728977, -8.472288), (-35.729646, -8.471522),
]
MATRIZ = [
    (-35.727382, -8.472644), (-35.727235, -8.472557), (-35.727219, -8.472574), (-35.727204, -8.472759),
    (-35.727226, -8.472770), (-35.727373, -8.472719), (-35.727392, -8.472662),
]
BUST = (-35.727345, -8.472748)
TERRACE_EDGES = ((-35.727330, -35.727290), (-35.727265, -35.727225))
TERRACE_NORTH, TERRACE_SOUTH = -8.472585, -8.472725
TERRACE_STEPS = 4
TERRACE_RISE_M = 0.25
FLAGPOLES = [(-35.727215, -8.472470), (-35.727215, -8.472505), (-35.727215, -8.472540)]
CHURCH_FRONT_BEARING = 276.0
STATION_CABLE_M = 7.0
PYLON_CABLE_M = 16.0
SECTIONS = ("floors", "quays", "roses", "bridges", "objects", "edges", "crossings", "wires", "halls", "ropeways", "terraces")
ATTRIBUTION = (
    "Centro de Bonito: © colaboradores do OpenStreetMap e Overture Maps Foundation (ODbL). Calçamento, postes, "
    "praças e mobiliário desenhados a partir de observação escrita do lugar"
)
ILLUSTRATIVE = ("posição dos postes, fios, bancos, busto, mastros, largura das calçadas e altura das torres do "
                "teleférico em Bonito")


def tile_of(point: list) -> tuple[int, int]:
    return math.floor((point[0] + 180) / TILE_DEGREES), math.floor((90 - point[1]) / TILE_DEGREES)


def tile_box(tile: tuple[int, int], projection: Projection):
    x, y = tile
    west, north = x * TILE_DEGREES - 180, 90 - y * TILE_DEGREES
    return box(*projection.metres(west, north - TILE_DEGREES), *projection.metres(west + TILE_DEGREES, north))


def read_footprints(folder: Path, projection: Projection, frame) -> list:
    found = []
    west, south, east, north = frame.bounds
    first = tile_of(projection.degrees((west, north)))
    last = tile_of(projection.degrees((east, south)))
    for x in range(first[0], last[0] + 1):
        for y in range(first[1], last[1] + 1):
            path = folder / str(x) / f"{y}.bin"
            if not path.exists():
                continue
            for building in json.loads(zlib.decompress(path.read_bytes()))["buildings"]:
                ring = [projection.metres(*point) for point in building["rings"][0]]
                if len(ring) >= 3:
                    found.append(Polygon(ring).buffer(0))
    return found


def surfaced_ids(folder: Path) -> set:
    return {street["id"] for path in folder.glob("*/*.bin")
            for street in json.loads(zlib.decompress(path.read_bytes()))["streets"]
            if street.get("marks", {}).get("surface")}


class Town:
    def __init__(self, streets: list, footprints: list, projection: Projection, surfaced: set):
        self.projection = projection
        centre = Point(projection.metres(*CENTRE))
        self.reach = centre.buffer(CENTRE_REACH_M, 32)
        self.streets = [street for street in streets if street.kind in COBBLED_KINDS and not street.bridge
                        and street.line.intersects(self.reach)]
        if not self.streets:
            raise SystemExit("nenhuma rua do centro nas ruas lidas")
        self.carriageway = unary_union([street.line.buffer(street.half, quad_segs=3)
                                        for street in streets if street.drivable
                                        and street.line.intersects(self.reach)])
        self.bare = [street for street in self.streets
                     if street.id not in surfaced or street.name in CLEAN_SETT_STREETS]
        self.footprints = footprints
        self.tree = STRtree(footprints)
        self.squares = [Polygon([projection.metres(*point) for point in ring]) for ring in (SAO_SEBASTIAO, MATRIZ)]

    def built(self, area):
        return unary_union([self.footprints[index] for index in self.tree.query(area, predicate="intersects")])

    def in_building(self, point: tuple) -> bool:
        return len(self.tree.query(Point(point).buffer(0.25), predicate="intersects")) > 0

    def floors(self) -> list:
        found = [("sett", DRAW_ORDER.get(street.kind, 6),
                  street.line.intersection(self.reach).buffer(street.half, quad_segs=3)) for street in self.bare]
        bands = unary_union([street.line.buffer(street.half + SIDEWALK_M, quad_segs=3) for street in self.streets])
        open_ground = bands.intersection(self.reach).difference(self.carriageway)
        squares = unary_union(self.squares)
        walk = open_ground.difference(squares)
        found.append(("walk_concrete", 0, walk.difference(self.built(walk))))
        lawn = self.squares[0].buffer(-LAWN_INSET_M)
        paved = squares.difference(lawn).difference(self.carriageway)
        found.append(("walk_pavers", 0, paved.difference(self.built(paved))))
        found.append(("lawn", 0, lawn))
        return found

    def kerbs(self) -> list:
        outline = self.carriageway.intersection(self.reach.buffer(20)).boundary.intersection(self.reach)
        pieces = []
        for part in lines_of(outline.simplify(0.15)):
            for start, end in pairwise(part.coords):
                length = math.dist(start, end)
                if length < SHORTEST_KERB_M:
                    continue
                count = math.ceil(length / KERB_PIECE_M)
                span = LineString([start, end])
                points = [span.interpolate(step / count, normalized=True).coords[0] for step in range(count + 1)]
                pieces += pairwise(points)
        return pieces

    def poles(self) -> tuple[list, list]:
        poles, wires = [], []
        near = defaultdict(list)
        buildings = prep(unary_union(self.footprints))
        for street in sorted(self.streets, key=lambda item: -item.line.length):
            if street.line.length < SHORTEST_STREET_FOR_POLES_M:
                continue
            row = []
            count = int(street.line.length // POLE_SPACING_M) + 1
            for step in range(count):
                along = (step + 0.5) * street.line.length / count
                spot = self.pole_spot(street, along)
                if spot is None or not self.reach.contains(Point(spot)):
                    continue
                column, line = int(spot[0] // SAME_POLE_M), int(spot[1] // SAME_POLE_M)
                if any(math.dist(spot, other) < SAME_POLE_M for dx in (-1, 0, 1) for dy in (-1, 0, 1)
                       for other in near[column + dx, line + dy]):
                    continue
                near[column, line].append(spot)
                target = street.line.interpolate(along)
                heading = heading_to(spot, (target.x, target.y))
                poles.append({"kind": "utility_pole", "point": spot, "heading": heading})
                if len(row) % LAMP_EVERY == 0:
                    poles.append({"kind": "arm", "point": spot, "heading": heading})
                row.append(spot)
            wires += [(first, second) for first, second in pairwise(row)
                      if math.dist(first, second) <= LONGEST_SPAN_M
                      and not buildings.intersects(LineString([first, second]))]
        return poles, wires

    def pole_spot(self, street, along: float):
        offset = street.half + POLE_FROM_KERB_M
        for side in (1.0, -1.0):
            spot = beside(street.line, along, side * offset)
            if not self.in_building(spot) and not self.carriageway.contains(Point(spot)):
                return spot
        return None

    def benches(self) -> list:
        square = self.squares[0]
        ring = square.buffer(-BENCH_INSET_M).exterior
        if ring is None:
            return []
        middle = square.centroid
        found = []
        for step in range(int(ring.length // BENCH_SPACING_M)):
            spot = ring.interpolate((step + 0.5) * BENCH_SPACING_M)
            point = (spot.x, spot.y)
            if not self.in_building(point) and not self.carriageway.contains(spot):
                found.append({"kind": "bench", "point": point, "heading": heading_to(point, (middle.x, middle.y))})
        return found

    def monuments(self) -> list:
        metres = self.projection.metres
        found = [{"kind": "bust", "point": metres(*BUST), "heading": CHURCH_FRONT_BEARING}]
        return found + [{"kind": "flagpole", "point": metres(*spot), "heading": CHURCH_FRONT_BEARING}
                        for spot in FLAGPOLES]


def ropeway_spans(path: Path) -> list:
    elements = json.loads(path.read_text(encoding="utf-8"))["elements"]
    stations = {(item["lon"], item["lat"]) for item in elements
                if item.get("tags", {}).get("aerialway") == "station"}
    spans = []
    for way in elements:
        if way["type"] != "way" or way.get("tags", {}).get("aerialway") != "gondola":
            continue
        points = [(node["lon"], node["lat"]) for node in way["geometry"]]
        heights = [STATION_CABLE_M if index in (0, len(points) - 1) or point in stations else PYLON_CABLE_M
                   for index, point in enumerate(points)]
        spans += [{"line": [list(first), list(second)], "heights_m": [low, high]}
                  for (first, low), (second, high) in pairwise(zip(points, heights))]
    return spans


def terraces() -> list:
    return [{"corners": [[west, TERRACE_NORTH], [west, TERRACE_SOUTH], [east, TERRACE_SOUTH], [east, TERRACE_NORTH]],
             "steps": TERRACE_STEPS, "rise_m": TERRACE_RISE_M} for west, east in TERRACE_EDGES]


def read_tiles(folder: Path) -> defaultdict:
    tiles = defaultdict(lambda: {section: [] for section in SECTIONS})
    for path in folder.glob("*/*.bin"):
        content = json.loads(zlib.decompress(path.read_bytes()))
        tiles[int(path.parent.name), int(path.stem)].update(content)
    return tiles


def add_floors(tiles, counts: Counter, town: Town) -> None:
    projection = town.projection
    for kind, order, area in town.floors():
        if area.is_empty:
            continue
        west, south, east, north = area.bounds
        first, last = tile_of(projection.degrees((west, north))), tile_of(projection.degrees((east, south)))
        for x in range(first[0], last[0] + 1):
            for y in range(first[1], last[1] + 1):
                for polygon in polygons_of(area.intersection(tile_box((x, y), projection))):
                    polygon = polygon.simplify(0.1)
                    if polygon.geom_type != "Polygon" or polygon.area < SMALLEST_AREA_M2:
                        continue
                    rings = [[projection.degrees(point) for point in ring.coords[:-1]]
                             for ring in (polygon.exterior, *polygon.interiors)]
                    tiles[x, y]["floors"].append({"kind": kind, "order": order, "rings": rings})
                    counts[kind] += 1


def add_town(tiles, counts: Counter, town: Town) -> None:
    projection = town.projection
    present = [item for content in tiles.values() for item in content["objects"]]
    has_wires = any(town.reach.contains(Point(projection.metres(*span[0])))
                    for content in tiles.values() for span in content["wires"])
    seated = unary_union([square.buffer(SQUARE_REACH_M) for square in town.squares])
    has_benches = any(item["kind"] == "bench" and seated.contains(Point(projection.metres(*item["point"])))
                      for item in present)
    add_floors(tiles, counts, town)
    for first, second in town.kerbs():
        ends = [projection.degrees(first), projection.degrees(second)]
        tiles[tile_of(ends[0])]["edges"].append({"kind": "kerb", "line": ends})
        counts["kerb"] += 1
    poles, wires = ([], []) if has_wires else town.poles()
    benches = [] if has_benches else town.benches()
    for item in poles + benches + town.monuments():
        point = projection.degrees(item["point"])
        tiles[tile_of(point)]["objects"].append({**item, "point": point})
        counts[item["kind"]] += 1
    for first, second in wires:
        ends = [projection.degrees(first), projection.degrees(second)]
        tiles[tile_of(ends[0])]["wires"].append(ends)
        counts["wire_span"] += 1


def metadata_of(source: Path, counts: Counter) -> dict:
    path = source / "metadata.json"
    metadata = json.loads(path.read_text(encoding="utf-8")) if path.exists() else {
        "source": "OpenStreetMap e Overture Maps Foundation", "attribution": "", "license": "ODbL-1.0",
        "level": LEVEL, "encoding": "zlib-json", "bounds": list(BOUNDS), "illustrative": [], "counts": {},
    }
    if ATTRIBUTION not in metadata["attribution"]:
        metadata["attribution"] = f"{metadata['attribution']} {ATTRIBUTION}".strip()
    if ILLUSTRATIVE not in metadata["illustrative"]:
        metadata["illustrative"].append(ILLUSTRATIVE)
    west, south, east, north = metadata["bounds"]
    metadata["bounds"] = [min(west, BOUNDS[0]), min(south, BOUNDS[1]), max(east, BOUNDS[2]), max(north, BOUNDS[3])]
    metadata["generated"] = date.today().isoformat()
    metadata["counts"] = {**metadata.get("counts", {}), **{f"centre_{kind}": value
                                                          for kind, value in sorted(counts.items())}}
    return metadata


def main() -> None:
    parser = argparse.ArgumentParser(description="Acrescenta o detalhe do centro de Bonito aos blocos.")
    parser.add_argument("--from", dest="source", type=Path, required=True, help="pasta city_details da base")
    parser.add_argument("--to", dest="output", type=Path, required=True, help="pasta city_details nova")
    parser.add_argument("--streets", type=Path, required=True, help="pasta streets da região")
    parser.add_argument("--buildings", type=Path, required=True, help="pasta buildings da região")
    parser.add_argument("--ropeways", type=Path, required=True, help="JSON do Overpass com o teleférico")
    options = parser.parse_args()
    if options.source.resolve() == options.output.resolve():
        raise SystemExit("a saída precisa ser outra pasta, não a da base")
    projection = Projection(BOUNDS)
    frame = box(*projection.metres(*BOUNDS[:2]), *projection.metres(*BOUNDS[2:]))
    streets = read_streets(options.streets, BOUNDS, projection)
    footprints = read_footprints(options.buildings, projection, frame)
    town = Town(streets, footprints, projection, surfaced_ids(options.streets))
    tiles = read_tiles(options.source)
    counts = Counter()
    add_town(tiles, counts, town)
    for content in tiles.values():
        content["ropeways"], content["terraces"] = [], []
    for terrace in terraces():
        tiles[tile_of(terrace["corners"][0])]["terraces"].append(terrace)
        counts["terrace"] += 1
    for span in ropeway_spans(options.ropeways):
        tiles[tile_of(span["line"][0])]["ropeways"].append(span)
        counts["ropeway_span"] += 1
    shutil.rmtree(options.output, ignore_errors=True)
    for (x, y), content in tiles.items():
        (options.output / str(x)).mkdir(parents=True, exist_ok=True)
        compressed = zlib.compress(json.dumps(content, ensure_ascii=False, separators=(",", ":")).encode(), 9)
        (options.output / str(x) / f"{y}.bin").write_bytes(compressed)
    heritage = options.source / "heritage.json"
    content = heritage.read_text(encoding="utf-8") if heritage.exists() else '{"replaced":[],"zones":[]}'
    (options.output / "heritage.json").write_text(content, encoding="utf-8")
    metadata = json.dumps(metadata_of(options.source, counts), indent=2, ensure_ascii=False)
    (options.output / "metadata.json").write_text(metadata + "\n", encoding="utf-8")
    print(f"bonito: {len(tiles)} blocos, {dict(counts)}")


if __name__ == "__main__":
    main()
