# /// script
# requires-python = ">=3.11"
# dependencies = ["pmtiles==3.5.0", "mapbox-vector-tile==2.2.0", "shapely==2.2.0", "pyshp==3.2.0"]
# ///
import json
import math
import multiprocessing
import shutil
import sys
import zlib
from collections import Counter, defaultdict
from collections.abc import Iterator
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "water"))

from check_mouths import OCEAN, Water
from datasets import DATA, OUTPUT_ROOT, WORLD_BOUNDS
from openstreetmap_world import DECIMALS, LEVEL
from protomaps_remote import BUILD
from tiling import Grid, clip_line

RANKS_BY_LENGTH_KM = ((1000, 3), (300, 5), (100, 7), (30, 9))
NAMED_RANK = 10
UNNAMED_RANK = 11
NAME_CELL_DEGREES = 3.0
MOUTH_CELLS = 4
MOUTH_REACH_CELLS = 4.25
NEARLY_EDGE_DEGREES = 2e-4
COARSE_LEVELS = (3, 6)
KILOMETRES_PER_DEGREE = 111.0
COMPRESSION = 6
WORKERS = 8
CONTEXT: tuple = ()


def tile_paths() -> list[Path]:
    return sorted((OUTPUT_ROOT / "rivers" / str(LEVEL)).glob("*/*.bin"))


def read(path: Path) -> dict:
    return json.loads(zlib.decompress(path.read_bytes()))


def cell_of(point: list[float]) -> tuple[int, int]:
    return math.floor(point[0] / NAME_CELL_DEGREES), math.floor(point[1] / NAME_CELL_DEGREES)


def length_km(points: list) -> float:
    return sum(
        math.hypot((b[0] - a[0]) * math.cos(math.radians(a[1])), b[1] - a[1]) * KILOMETRES_PER_DEGREE
        for a, b in zip(points, points[1:])
    )


def measure_tile(path: Path) -> tuple[dict, list]:
    lengths, ends = defaultdict(float), []
    for river in read(path)["rivers"]:
        points = river["points"]
        ends += (hash(tuple(points[0])), hash(tuple(points[-1])))
        if river["name"]:
            lengths[river["name"], cell_of(points[0])] += length_km(points)
    return dict(lengths), ends


def rank_of(river: dict, lengths: dict) -> int:
    name = river["name"]
    if not name:
        return UNNAMED_RANK
    column, row = cell_of(river["points"][0])
    total = sum(lengths.get((name, (column + i, row + j)), 0.0) for i in (-1, 0, 1) for j in (-1, 0, 1))
    return next((rank for minimum, rank in RANKS_BY_LENGTH_KM if total >= minimum), NAMED_RANK)


def sea_near(water: Water, point: list[float]) -> tuple[float, float] | None:
    column, row = water.cell(*point)
    if water.at((column, row)) == OCEAN:
        return None
    reach = range(-MOUTH_CELLS, MOUTH_CELLS + 1)
    found = [
        (math.hypot(i, j), column + i, row + j)
        for i in reach
        for j in reach
        if math.hypot(i, j) <= MOUTH_REACH_CELLS and water.at((column + i, row + j)) == OCEAN
    ]
    if not found:
        return None
    _, column, row = min(found)
    latitude, longitude = water.place((column, row))
    return longitude, latitude


def mouth_extensions(water: Water, rivers: list, ends: Counter) -> Iterator[tuple[dict, list]]:
    for river in rivers:
        for end in (river["points"][0], river["points"][-1]):
            if ends[hash(tuple(end))] == 1 and (sea := sea_near(water, end)):
                yield river, [tuple(end), sea]


def write(path: Path, content: dict) -> int:
    text = json.dumps(content, ensure_ascii=False, separators=(",", ":"))
    compressed = zlib.compress(text.encode(), COMPRESSION)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(compressed)
    return len(compressed)


def publish_metadata() -> None:
    current = json.loads((DATA / "rivers/metadata.json").read_text(encoding="utf-8"))
    for level in COARSE_LEVELS if OUTPUT_ROOT != DATA else ():
        shutil.copytree(DATA / "rivers" / str(level), OUTPUT_ROOT / "rivers" / str(level), dirs_exist_ok=True)
    metadata = current | {
        "source": f"Natural Earth 1:10m (níveis 3 e 6); OpenStreetMap via Protomaps {BUILD} (nível {LEVEL})",
        "attribution": "Made with Natural Earth. Rios e lagos: © colaboradores do OpenStreetMap (ODbL), via Protomaps",
        "license": "ODbL-1.0 (níveis 3 e 6 em domínio público)",
        "data_timestamp": f"{BUILD[:4]}-{BUILD[4:6]}-{BUILD[6:]}",
        "levels": [*COARSE_LEVELS, LEVEL],
        "tiled_levels": [LEVEL],
        "rank_source": "natural_earth_scalerank (3 e 6), comprimento do rio de mesmo nome (7)",
    }
    text = json.dumps(metadata, indent=2, ensure_ascii=False) + "\n"
    (OUTPUT_ROOT / "rivers/metadata.json").write_text(text, encoding="utf-8")


def finish_tile(path: Path) -> tuple[Counter, list]:
    lengths, ends, water, grid = CONTEXT
    content = read(path)
    ranks = Counter()
    for river in content["rivers"]:
        river["rank"] = rank_of(river, lengths)
        ranks[river["rank"]] += 1
    extensions = [
        (tile, river | {"points": points})
        for river, line in mouth_extensions(water, content["rivers"], ends)
        for tile, points in clip_line(line, grid)
    ]
    write(path, content)
    return ranks, extensions


def main() -> None:
    global CONTEXT
    marker = OUTPUT_ROOT / "source/rivers/protomaps" / BUILD / "ranked"
    if marker.exists():
        raise SystemExit("Os rios já foram classificados. Gere os blocos de novo para repetir.")
    paths = tile_paths()
    context = multiprocessing.get_context("fork")
    lengths, ends = defaultdict(float), Counter()
    with context.Pool(WORKERS) as pool:
        for found_lengths, found_ends in pool.imap_unordered(measure_tile, paths, chunksize=8):
            for key, value in found_lengths.items():
                lengths[key] += value
            ends.update(found_ends)
    print(f"{len(paths)} blocos medidos", flush=True)
    CONTEXT = (lengths, ends, Water(DATA / "water"), Grid(LEVEL, DECIMALS, WORLD_BOUNDS))
    extra, ranks, extended = defaultdict(list), Counter(), 0
    with context.Pool(WORKERS) as pool:
        for found_ranks, extensions in pool.imap_unordered(finish_tile, paths, chunksize=8):
            ranks += found_ranks
            extended += len(extensions)
            for tile, river in extensions:
                extra[tile].append(river)
    for (x, y), rivers in extra.items():
        path = OUTPUT_ROOT / "rivers" / str(LEVEL) / str(x) / f"{y}.bin"
        content = read(path) if path.exists() else {"rivers": [], "areas": []}
        content["rivers"] += rivers
        write(path, content)
    marker.parent.mkdir(parents=True, exist_ok=True)
    marker.write_text("")
    publish_metadata()
    size = sum(path.stat().st_size for path in (OUTPUT_ROOT / "rivers").glob("*/*/*.bin"))
    print(f"{extended} trechos ligados ao mar, linhas por nível de importância {dict(sorted(ranks.items()))}")
    print(f"data/rivers: {size / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
