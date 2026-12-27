# /// script
# requires-python = ">=3.11"
# ///
import argparse
import json
import math
import sys
import zlib
from collections import Counter, defaultdict, deque
from functools import lru_cache
from pathlib import Path

REGIONS = Path(__file__).resolve().parents[2] / "data/regions"
LAND, OCEAN, LAKE, RIVER = 0, 1, 2, 3
SAMPLES = 257
CELLS = 256
SEARCH_CELLS = 30
MOUTH_CLASSES = ("river", "canal")
SIDES = ((1, 0), (-1, 0), (0, 1), (0, -1))
SIDES_AND_CORNERS = (*SIDES, (1, 1), (1, -1), (-1, 1), (-1, -1))
WORLD_CELL = 3.0
WORLD_MOUTH_CELLS = 3
MOST_LISTED = 40


class Water:
    def __init__(self, folder: Path):
        self.folder = folder
        self.level = json.loads((folder / "metadata.json").read_text(encoding="utf-8"))["max_level"]
        self.cells_per_degree = CELLS * 2**self.level / 180
        self.metres = 111_320 / self.cells_per_degree
        self.tiles: dict[tuple[int, int], bytes | None] = {}

    def cell(self, longitude: float, latitude: float) -> tuple[int, int]:
        return round((longitude + 180) * self.cells_per_degree), round((90 - latitude) * self.cells_per_degree)

    def place(self, cell: tuple[int, int]) -> tuple[float, float]:
        return 90 - cell[1] / self.cells_per_degree, cell[0] / self.cells_per_degree - 180

    def at(self, cell: tuple[int, int]) -> int | None:
        tile = cell[0] // CELLS, cell[1] // CELLS
        if tile not in self.tiles:
            path = self.folder / f"{self.level}/{tile[0]}/{tile[1]}.bin"
            self.tiles[tile] = zlib.decompress(path.read_bytes()) if path.exists() else None
        classes = self.tiles[tile]
        return None if classes is None else classes[cell[1] % CELLS * SAMPLES + cell[0] % CELLS]


def line_cells(water: Water, points: list) -> set[tuple[int, int]]:
    found = set()
    for start, end in zip(points, points[1:]):
        (x0, y0), (x1, y1) = water.cell(*start), water.cell(*end)
        steps = max(abs(x1 - x0), abs(y1 - y0), 1)
        found.update((round(x0 + (x1 - x0) * i / steps), round(y0 + (y1 - y0) * i / steps)) for i in range(steps + 1))
    return found


def area_cells(water: Water, rings: list) -> set[tuple[int, int]]:
    found = set()
    scale = water.cells_per_degree
    crossings = defaultdict(list)
    for ring in rings:
        for (x0, y0), (x1, y1) in zip(ring, ring[1:]):
            (c0, r0), (c1, r1) = ((x0 + 180) * scale, (90 - y0) * scale), ((x1 + 180) * scale, (90 - y1) * scale)
            if r0 > r1:
                (c0, r0), (c1, r1) = (c1, r1), (c0, r0)
            for row in range(math.ceil(r0), math.ceil(r1)):
                crossings[row].append(c0 + (c1 - c0) * (row - r0) / (r1 - r0))
    for row, columns in crossings.items():
        columns.sort()
        for start, end in zip(columns[::2], columns[1::2]):
            found.update((column, row) for column in range(math.ceil(start), math.floor(end) + 1))
    return found


def load(water: Water, folder: Path) -> tuple[set, dict]:
    level = max(int(path.name) for path in folder.iterdir() if path.is_dir())
    drawn, ends = set(), defaultdict(Counter)
    for path in (folder / str(level)).glob("*/*.bin"):
        content = json.loads(zlib.decompress(path.read_bytes()))
        for area in content["areas"]:
            drawn |= area_cells(water, area["rings"])
        for river in content["rivers"]:
            drawn |= line_cells(water, river["points"])
            if river["class"] in MOUTH_CLASSES and river["name"]:
                ends[river["name"]].update((tuple(river["points"][0]), tuple(river["points"][-1])))
    return drawn, ends


def nearest_sea(water: Water, start: tuple[int, int], passes, steps=SIDES) -> float | None:
    queue, seen = deque([start]), {start}
    while queue:
        cell = queue.popleft()
        if water.at(cell) == OCEAN:
            return math.dist(cell, start) * water.metres
        for step in steps:
            following = cell[0] + step[0], cell[1] + step[1]
            if following not in seen and math.dist(following, start) <= SEARCH_CELLS and passes(following):
                seen.add(following)
                queue.append(following)
    return None


def check(region: Path) -> tuple[int, list[str]]:
    water = Water(region / "water")
    drawn, ends = load(water, region / "rivers")
    is_wet = lambda cell: water.at(cell) in (OCEAN, LAKE, RIVER) or cell in drawn
    mouths, blocked = 0, []
    for name, points in sorted(ends.items()):
        near = []
        for point, count in points.items():
            start = water.cell(*point)
            if count == 1 and (distance := nearest_sea(water, start, lambda cell: True)) is not None:
                near.append((distance, start))
        if not near:
            continue
        mouths += 1
        if all(nearest_sea(water, start, is_wet) is None for _, start in near):
            distance, start = min(near)
            latitude, longitude = water.place(start)
            blocked.append(f"{name}: terra entre o rio e o mar, a {distance:.0f} m ({latitude:.5f}, {longitude:.5f})")
    return mouths, blocked


def sea_distance(water: Water, start: tuple[int, int]) -> float | None:
    reach = range(-WORLD_MOUTH_CELLS, WORLD_MOUTH_CELLS + 1)
    found = [math.hypot(i, j) for i in reach for j in reach if water.at((start[0] + i, start[1] + j)) == OCEAN]
    return min(found) * water.metres if found else None


class WorldDrawing:
    def __init__(self, water: Water, folder: Path, level: int):
        self.water = water
        self.folder = folder / str(level)
        self.degrees = 180 / 2**level
        self.cells = lru_cache(maxsize=256)(self.read_cells)

    def read_cells(self, tile: tuple[int, int]) -> set:
        path = self.folder / f"{tile[0]}/{tile[1]}.bin"
        if not path.exists():
            return set()
        content = json.loads(zlib.decompress(path.read_bytes()))
        drawn = set()
        for area in content["areas"]:
            drawn |= area_cells(self.water, area["rings"])
        for river in content["rivers"]:
            drawn |= line_cells(self.water, river["points"])
        return drawn

    def is_wet(self, cell: tuple[int, int]) -> bool:
        if self.water.at(cell) in (OCEAN, LAKE, RIVER):
            return True
        latitude, longitude = self.water.place(cell)
        column = math.floor((longitude + 180) / self.degrees)
        row = math.floor((90 - latitude) / self.degrees)
        return any(cell in self.cells((column + i, row + j)) for i in (0, -1, 1) for j in (0, -1, 1))


def check_world(data: Path, sample: int) -> tuple[int, list[str]]:
    water = Water(data / "water")
    level = max(json.loads((data / "rivers/metadata.json").read_text(encoding="utf-8"))["tiled_levels"])
    drawing = WorldDrawing(water, data / "rivers", level)
    ends = defaultdict(Counter)
    for path in sorted((data / "rivers" / str(level)).glob("*/*.bin"))[::sample]:
        for river in json.loads(zlib.decompress(path.read_bytes()))["rivers"]:
            if river["class"] in MOUTH_CLASSES and river["name"]:
                first, last = river["points"][0], river["points"][-1]
                key = river["name"], math.floor(first[0] / WORLD_CELL), math.floor(first[1] / WORLD_CELL)
                ends[key].update((tuple(first), tuple(last)))
    mouths, blocked = 0, []
    for (name, _, _), points in sorted(ends.items()):
        near = []
        for point, count in points.items():
            start = water.cell(*point)
            if count == 1 and (distance := sea_distance(water, start)) is not None:
                near.append((distance, start))
        if not near:
            continue
        mouths += 1
        if all(nearest_sea(water, start, drawing.is_wet, SIDES_AND_CORNERS) is None for _, start in near):
            distance, start = min(near)
            latitude, longitude = water.place(start)
            blocked.append(f"{name}: terra entre o rio e o mar, a {distance:.0f} m ({latitude:.5f}, {longitude:.5f})")
    return mouths, blocked


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Confere se todo rio com nome chega ao mar sem terra no caminho.")
    parser.add_argument("cities", nargs="*")
    parser.add_argument("--regions", type=Path, default=REGIONS)
    parser.add_argument("--world", type=Path, help="pasta data com rivers e water do planeta")
    parser.add_argument("--sample", type=int, default=1, help="confere um a cada N blocos do mundo")
    options = parser.parse_args()
    if options.world:
        mouths, blocked = check_world(options.world, options.sample)
        print(f"mundo: {mouths} fozes conferidas, {len(blocked)} com problema")
        for line in blocked[:MOST_LISTED]:
            print("  " + line)
        raise SystemExit(bool(blocked))
    cities = options.cities or sorted(path.parent.name for path in options.regions.glob("*/rivers") if (path.parent / "water").exists())
    total = 0
    for city in cities:
        mouths, blocked = check(options.regions / city)
        total += len(blocked)
        print(f"{city}: {mouths} fozes conferidas, {len(blocked)} com problema")
        for line in blocked:
            print("  " + line)
    raise SystemExit(bool(total))


if __name__ == "__main__":
    main()
