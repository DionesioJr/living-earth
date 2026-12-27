# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import argparse
import json
import math
import shutil
import zlib
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from functools import partial
from pathlib import Path

from shapely import STRtree
from shapely.geometry import Polygon
from shapely.ops import unary_union

TILE_DEGREES = 180 / 2**14
METRES_PER_DEGREE = 111_195.0
TOUCHING_M2 = 0.5
SAME_SHARE = 0.7
CONTAINED_SHARE = 0.85
TALLER_M = 1.5
SUNK_INTO_THE_BASE_M = 0.6
SMALLEST_M2 = 6.0
THINNEST_M = 0.6
UNKNOWN_HEIGHT_M = 3.0


class Body:
    def __init__(self, building: dict, home: bool, origin: tuple[float, float]):
        self.building, self.home = building, home
        self.scale = METRES_PER_DEGREE * math.cos(math.radians(origin[1])), METRES_PER_DEGREE
        self.origin = origin
        self.shape = Polygon(*self.rings()).buffer(0)
        self.area = self.shape.area
        self.height = building.get("height") or building.get("estimated_height") or UNKNOWN_HEIGHT_M
        self.rank = (building["id"].startswith("recife:"), building.get("height") is not None,
                     building.get("name") is not None, round(self.area, 1), building["id"])

    def rings(self) -> tuple[list, list]:
        flat = [[((x - self.origin[0]) * self.scale[0], (y - self.origin[1]) * self.scale[1]) for x, y in ring]
                for ring in self.building["rings"]]
        return flat[0], flat[1:]

    def degrees(self, polygon: Polygon) -> list:
        return [[[round(self.origin[0] + x / self.scale[0], 7), round(self.origin[1] + y / self.scale[1], 7)]
                 for x, y in ring.coords] for ring in (polygon.exterior, *polygon.interiors)]


def read(folder: Path, x: int, y: int) -> dict | None:
    path = folder / str(x) / f"{y}.bin"
    return json.loads(zlib.decompress(path.read_bytes())) if path.exists() else None


def verdict(body: Body, others: list[Body]) -> tuple[str, object]:
    cuts, base = [], 0.0
    for other in others:
        shared = body.shape.intersection(other.shape).area
        if shared < TOUCHING_M2:
            continue
        mine, theirs = shared / body.area, shared / other.area
        if min(mine, theirs) > SAME_SHARE:
            if body.rank < other.rank:
                return "repeated", None
        elif mine > CONTAINED_SHARE:
            if body.height <= other.height + TALLER_M:
                return "hidden", None
            base = max(base, other.height - SUNK_INTO_THE_BASE_M)
        elif theirs > CONTAINED_SHARE:
            continue
        elif body.rank < other.rank:
            cuts.append(other.shape)
    if not cuts:
        return ("tower", base) if base > 0.0 else ("kept", None)
    left = body.shape.difference(unary_union(cuts)).buffer(-THINNEST_M / 2, join_style="mitre")
    left = left.buffer(THINNEST_M / 2, join_style="mitre").intersection(body.shape)
    pieces = [piece for piece in getattr(left, "geoms", [left]) if isinstance(piece, Polygon)]
    largest = max(pieces, key=lambda piece: piece.area, default=None)
    if largest is None or largest.area < SMALLEST_M2:
        return "covered", None
    return "trimmed", (largest, base)


def separate(folder: Path, output: Path, tile: tuple[int, int]) -> Counter:
    x, y = tile
    origin = ((x + 0.5) * TILE_DEGREES - 180, 90 - (y + 0.5) * TILE_DEGREES)
    bodies, content = [], read(folder, x, y)
    for dx in (0, -1, 1):
        for dy in (0, -1, 1):
            found = content if dx == dy == 0 else read(folder, x + dx, y + dy)
            for building in (found or {"buildings": []})["buildings"]:
                body = Body(building, dx == dy == 0, origin)
                if body.area > 0.0:
                    bodies.append(body)
    tree, report, kept = STRtree([body.shape for body in bodies]), Counter(), []
    for index, body in enumerate(bodies):
        if not body.home:
            continue
        near = [bodies[other] for other in tree.query(body.shape) if other != index]
        near = [other for other in near if other.building["id"] != body.building["id"]]
        decision, detail = verdict(body, near)
        report[decision] += 1
        if decision in ("repeated", "hidden", "covered"):
            continue
        building = dict(body.building)
        if decision == "trimmed":
            building["rings"] = body.degrees(detail[0])
            detail = detail[1]
        if detail:
            building["min_height"] = round(max(building.get("min_height") or 0.0, detail), 2)
        kept.append(building)
    content["buildings"] = kept
    path = output / str(x) / f"{y}.bin"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(zlib.compress(json.dumps(content, ensure_ascii=False, separators=(",", ":")).encode(), 9))
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description="Separa os prédios que ocupam o mesmo lugar.")
    parser.add_argument("--from", dest="source", type=Path, required=True, help="pasta buildings pronta")
    parser.add_argument("--to", dest="output", type=Path, required=True, help="pasta buildings nova")
    parser.add_argument("--processes", type=int, default=4)
    options = parser.parse_args()
    if options.source.resolve() == options.output.resolve():
        raise SystemExit("--from e --to precisam ser pastas diferentes")
    tiles = [(int(path.parent.name), int(path.stem)) for path in options.source.glob("*/*.bin")]
    shutil.rmtree(options.output, ignore_errors=True)
    report = Counter()
    with ProcessPoolExecutor(options.processes) as pool:
        for found in pool.map(partial(separate, options.source, options.output), tiles, chunksize=8):
            report += found
    metadata = json.loads((options.source / "metadata.json").read_text(encoding="utf-8"))
    metadata["count"] = sum(report[name] for name in ("kept", "tower", "trimmed"))
    metadata["separated"] = dict(report)
    (options.output / "metadata.json").write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n",
                                                  encoding="utf-8")
    print(json.dumps(dict(report)))


if __name__ == "__main__":
    main()
