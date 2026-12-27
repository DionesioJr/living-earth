# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely==2.1.2"]
# ///
import argparse
import json
import math
import shutil
import sys
import zlib
from collections import Counter, defaultdict
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "city_details"))

from crossings import build_crossings
from geometry import Projection
from obstacles import Buildings, Spots
from roadside import facing_street, off_the_road, placed, point_kind, sign_kind
from shapely.geometry import LineString, Point
from street_index import StreetIndex, frame_at, read_streets

from audit_rules import POLE_KINDS, SIGN_KINDS
from regions import REGIONS_DIR

LEVEL_14 = 180 / 2**14
AREA = (-35.07, -8.27, -34.67, -7.86)
ROADSIDE_KINDS = POLE_KINDS | SIGN_KINDS | {"bus_stop", "waste_bin", "recycling_bin", "bike_rack"}
INSIDE_KERB_M = 0.3
BESIDE_KERB_M = 3.0
SMALLEST_MOVE_M = 0.1
REACH_OF_KIND = {"signal": 20.0, "bus_stop": 18.0}
KERB_OVERLAP_M = 0.2
KERB_GAP_M = 0.35
NEAR_STREET_M = 25.0
STREETS_TRIED = 4
SLIDES_M = (0.0, 2.0, -2.0, 4.0, -4.0, 6.0, -6.0, 9.0, -9.0, 12.0, -12.0)
CREDIT = " Piso das ruas: Prefeitura do Recife, Trechos de Logradouros (ODbL)."
SECTIONS = ("floors", "quays", "roses", "bridges", "objects", "edges", "crossings", "wires", "halls")


def tile_of(point: list) -> tuple[int, int]:
    return math.floor((point[0] + 180) / LEVEL_14), math.floor((90 - point[1]) / LEVEL_14)


def read_tiles(folder: Path) -> dict:
    tiles = defaultdict(lambda: {section: [] for section in SECTIONS})
    for path in folder.glob("*/*.bin"):
        tiles[int(path.parent.name), int(path.stem)].update(json.loads(zlib.decompress(path.read_bytes())))
    return tiles


class Kerbs:
    def __init__(self, before: list, after: list):
        self.index = StreetIndex(before)
        self.after = defaultdict(list)
        for street in after:
            self.after[street.id].append(street)

    def follow(self, point: tuple) -> tuple | None:
        beside = [(distance - street.half, number, street, distance)
                  for number, (street, distance) in enumerate(self.index.near(point, 14.0))
                  if street.drivable and not street.bridge
                  and street.half - INSIDE_KERB_M <= distance <= street.half + BESIDE_KERB_M]
        if not beside:
            return None
        outside, _, old, distance = min(beside)
        along = old.line.project(Point(point))
        foot, (east, north) = frame_at(old.line, along)
        side = 1.0 if (point[0] - foot[0]) * -north + (point[1] - foot[1]) * east >= 0 else -1.0
        pieces = self.after.get(old.id)
        if not pieces:
            return None
        new = min(pieces, key=lambda street: street.line.distance(Point(foot)))
        target, (east, north) = frame_at(new.line, new.line.project(Point(foot)))
        across = new.half + max(distance - old.half, 0.0)
        moved = target[0] - north * side * across, target[1] + east * side * across
        return moved if math.dist(moved, point) >= SMALLEST_MOVE_M else None


def move_objects(tiles: dict, kerbs: Kerbs, index: StreetIndex, buildings, projection, report: Counter) -> None:
    moved_from = {}
    for content in tiles.values():
        kept = []
        for item in content["objects"]:
            if item["kind"] in ROADSIDE_KINDS:
                point = projection.metres(*item["point"])
                place = kerbs.follow(point) or point
                if index.in_carriageway(place):
                    place = off_the_road(place, index, buildings)
                    if place is None:
                        report["objects_without_room"] += 1
                        continue
                if place != point:
                    target = projection.degrees(place)
                    moved_from[tuple(item["point"])] = target
                    item["point"] = target
                    report["objects_moved"] += 1
            kept.append(item)
        content["objects"] = kept
    for content in tiles.values():
        content["wires"] = [[moved_from.get(tuple(end), end) for end in wire] for wire in content["wires"]]


def regroup(tiles: dict) -> dict:
    result = defaultdict(lambda: {section: [] for section in SECTIONS})
    for key, content in tiles.items():
        for section in SECTIONS:
            for item in content[section]:
                if section == "objects" or section == "crossings":
                    result[tile_of(item["point"])][section].append(item)
                elif section == "wires":
                    result[tile_of(item[0])][section].append(item)
                else:
                    result[key][section].append(item)
    return result


def replace_crossings(tiles: dict, elements: list, index: StreetIndex, projection, frame, report: Counter) -> None:
    found, unplaced = build_crossings(elements, projection, frame, index)
    spots = Spots([crossing["point"] for crossing in found])
    for content in tiles.values():
        old = [crossing for crossing in content["crossings"]
               if not spots.within(projection.metres(*crossing["point"]), 7.9)
               and not list(index.near(projection.metres(*crossing["point"]), 2.5))]
        report["crossings_kept_off_streets"] += len(old)
        content["crossings"] = old
    for crossing in found:
        point = projection.degrees(crossing["point"])
        tiles[tile_of(point)]["crossings"].append({**crossing, "point": point})
    report["crossings"] = len(found)
    report["crossings_off_street"] = unplaced


def unmatched(points: list, drawn: list, reach: float) -> list[int]:
    spots = Spots(drawn)
    pairs = sorted((math.dist(point, other), number, other)
                   for number, point in enumerate(points) for other in near(spots, point)
                   if math.dist(point, other) < reach)
    taken_nodes, taken_drawn = set(), set()
    for _, number, other in pairs:
        if number not in taken_nodes and other not in taken_drawn:
            taken_nodes.add(number)
            taken_drawn.add(other)
    return [number for number in range(len(points)) if number not in taken_nodes]


def clear_spot(spot: tuple, index: StreetIndex, buildings) -> bool:
    return not index.in_carriageway(spot, -KERB_OVERLAP_M) and not buildings.contains(spot)


def at_the_kerb(point: tuple, index: StreetIndex, buildings) -> tuple | None:
    if clear_spot(point, index, buildings):
        return point
    beside = [(distance - street.half, number, street)
              for number, (street, distance) in enumerate(index.near(point, NEAR_STREET_M)) if street.drivable]
    for _, _, street in sorted(beside)[:STREETS_TRIED]:
        middle = street.line.project(Point(point))
        for slide in SLIDES_M:
            along = min(max(middle + slide, 0.0), street.line.length)
            foot, (east, north) = frame_at(street.line, along)
            nearer = 1.0 if (point[0] - foot[0]) * -north + (point[1] - foot[1]) * east >= 0 else -1.0
            for side in (nearer, -nearer):
                for across in (street.half + KERB_GAP_M, street.half - KERB_OVERLAP_M):
                    spot = foot[0] - north * side * across, foot[1] + east * side * across
                    if clear_spot(spot, index, buildings):
                        return spot
    return None


def add_missing(tiles: dict, elements: list, index: StreetIndex, buildings, projection, report: Counter) -> None:
    drawn: dict = {kind: [] for kind in REACH_OF_KIND}
    for content in tiles.values():
        for item in content["objects"]:
            if item["kind"] in drawn:
                drawn[item["kind"]].append(tuple(projection.metres(*item["point"])))
    wanted: dict = {kind: [] for kind in REACH_OF_KIND}
    for element in elements:
        tags = element.get("tags", {})
        if element["type"] != "node":
            continue
        kind = sign_kind(tags) if tags.get("highway") == "traffic_signals" else point_kind(tags)
        if kind in wanted:
            wanted[kind].append((projection.metres(element["lon"], element["lat"]), tags))
    for kind, nodes in wanted.items():
        for number in unmatched([point for point, _ in nodes], drawn[kind], REACH_OF_KIND[kind]):
            point, tags = nodes[number]
            item = placed(kind, point, tags, index, buildings)
            if (item is None or math.dist(item["point"], point) > REACH_OF_KIND[kind]
                    or not clear_spot(item["point"], index, buildings)):
                spot = at_the_kerb(point, index, buildings)
                if spot is None:
                    report[f"{kind}_without_room"] += 1
                    continue
                item = {"kind": kind, "point": spot, "heading": facing_street(spot, index)}
            item["point"] = projection.degrees(item["point"])
            tiles[tile_of(item["point"])]["objects"].append(item)
            report[f"{kind}_added"] += 1


def near(spots: Spots, point: tuple):
    column, row = spots.cell(point)
    for dx in range(-3, 4):
        for dy in range(-3, 4):
            yield from spots.cells.get((column + dx, row + dy), ())


def write_tiles(tiles: dict, output: Path) -> None:
    for (x, y), content in tiles.items():
        if not any(content.values()):
            continue
        (output / str(x)).mkdir(parents=True, exist_ok=True)
        text = json.dumps(content, ensure_ascii=False, separators=(",", ":"))
        (output / str(x) / f"{y}.bin").write_bytes(zlib.compress(text.encode(), 9))


def main() -> None:
    parser = argparse.ArgumentParser(description="Ajusta o mobiliário de rua à pista nova e completa o que falta.")
    parser.add_argument("--region", default="recife")
    parser.add_argument("--details", type=Path, required=True)
    parser.add_argument("--before", type=Path, required=True, help="blocos de ruas anteriores")
    parser.add_argument("--after", type=Path, required=True, help="blocos de ruas novos")
    parser.add_argument("--points", type=Path, required=True, help="osm_points.json da auditoria")
    parser.add_argument("--output", type=Path, required=True)
    options = parser.parse_args()
    if options.output.resolve() == options.details.resolve():
        raise SystemExit("A saída precisa ser uma pasta diferente da entrada.")
    projection = Projection(AREA)
    frame_corners = projection.metres(*AREA[:2]), projection.metres(*AREA[2:])
    frame = LineString(frame_corners).envelope
    after = read_streets(options.after, AREA, projection)
    index = StreetIndex(after)
    kerbs = Kerbs(read_streets(options.before, AREA, projection), after)
    buildings = Buildings(REGIONS_DIR / options.region / "buildings", projection)
    elements = json.loads(options.points.read_text(encoding="utf-8"))["elements"]
    tiles = read_tiles(options.details)
    report = Counter()
    move_objects(tiles, kerbs, index, buildings, projection, report)
    add_missing(tiles, elements, index, buildings, projection, report)
    replace_crossings(tiles, elements, index, projection, frame, report)
    shutil.rmtree(options.output, ignore_errors=True)
    options.output.mkdir(parents=True)
    write_tiles(regroup(tiles), options.output)
    if (options.details / "heritage.json").exists():
        shutil.copy(options.details / "heritage.json", options.output / "heritage.json")
    metadata = json.loads((options.details / "metadata.json").read_text(encoding="utf-8"))
    metadata["attribution"] = metadata["attribution"].replace(CREDIT, "") + CREDIT
    (options.output / "metadata.json").write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n",
                                                  encoding="utf-8")
    print(json.dumps(dict(sorted(report.items()))), flush=True)


if __name__ == "__main__":
    main()
